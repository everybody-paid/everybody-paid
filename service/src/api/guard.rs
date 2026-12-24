//! Around every request: the host we answer to, same origin for changes, a request id, rate limits per
//! client address, security headers, one log line and the counters of `/metrics`.

use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};

use axum::{
    extract::{ConnectInfo, MatchedPath, Request, State},
    http::{header, HeaderName, HeaderValue, Method},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

use super::{
    error::{not_allowed, slow_down},
    session::Renewed,
    Shared,
};
use crate::{log, keyring, sponsor::now};

/// Requests per minute from one client address.
const ALL_PER_MINUTE: u32 = 900;
/// Sign-in, invitations and checks, which somebody could try by the thousand.
const GUESSES_PER_MINUTE: u32 = 30;

/// The minute, and the calls of each client in it (all, and those that could be guesses).
type Window = (u64, HashMap<(IpAddr, bool), u32>);

#[derive(Default)]
pub struct Counters {
    window: Mutex<Window>,
    routes: Mutex<BTreeMap<(String, u16), (u64, u64)>>,
}

impl Counters {
    fn allow(&self, client: IpAddr, guessing: bool) -> bool {
        let mut window = self.window.lock().unwrap_or_else(|p| p.into_inner());
        if window.0 != now() / 60 {
            *window = (now() / 60, HashMap::new());
        }
        let count = window.1.entry((client, guessing)).or_default();
        *count += 1;
        *count <= if guessing { GUESSES_PER_MINUTE } else { ALL_PER_MINUTE }
    }

    fn count(&self, route: &str, status: u16, micros: u64) {
        let mut routes = self.routes.lock().unwrap_or_else(|p| p.into_inner());
        let entry = routes.entry((route.to_string(), status)).or_default();
        entry.0 += 1;
        entry.1 += micros;
    }

    /// Prometheus text format.
    pub fn render(&self) -> String {
        let routes = self.routes.lock().unwrap_or_else(|p| p.into_inner());
        let mut out = String::from(
            "# TYPE holdback_requests_total counter\n# TYPE holdback_request_seconds_total counter\n",
        );
        for ((route, status), (count, micros)) in routes.iter() {
            let labels = format!("{{route=\"{route}\",status=\"{status}\"}}");
            out += &format!("holdback_requests_total{labels} {count}\n");
            out += &format!("holdback_request_seconds_total{labels} {:.6}\n", *micros as f64 / 1e6);
        }
        out
    }
}

/// The service answers to its local name; a web page elsewhere that points its domain at this machine
/// (DNS rebinding) sends another name and is turned away.
pub fn local_name(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "localhost" | "127.0.0.1")
}

/// The address the request came from.
pub fn client(app: &Shared, request: &Request) -> IpAddr {
    let forwarded = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|h| h.to_str().ok())
        .filter(|_| app.config.trust_proxy)
        .and_then(|list| list.rsplit(',').next())
        .and_then(|last| last.trim().parse().ok());
    network(forwarded.unwrap_or_else(|| {
        let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
        peer.map_or(IpAddr::from([127, 0, 0, 1]), |p| p.0.ip())
    }))
}

/// One IPv6 subscriber has a whole /64: all of it counts as one caller.
fn network(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

/// Where a request came from, for the handlers that count by it.
#[derive(Clone, Copy)]
pub struct Origin(pub IpAddr);

fn set(response: &mut Response, name: &'static str, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().entry(HeaderName::from_static(name)).or_insert(value);
    }
}

fn headers(app: &Shared, path: &str, response: &mut Response) {
    set(response, "x-content-type-options", "nosniff");
    set(response, "referrer-policy", "no-referrer");
    set(response, "x-frame-options", "DENY");
    set(response, "cross-origin-opener-policy", "same-origin");
    set(response, "permissions-policy", "camera=(self), microphone=(), geolocation=()");
    if app.config.secure() {
        set(response, "strict-transport-security", "max-age=31536000");
    }
    if path.starts_with("/v1/") {
        set(response, "content-security-policy", "default-src 'none'; frame-ancestors 'none'");
        set(response, "cache-control", "no-store");
    } else {
        // The app reads the contracts from the RPC itself.
        let rpc = app.config.rpc.replace(',', " ");
        set(
            response,
            "content-security-policy",
            &format!(
                "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
                 img-src 'self' data: blob:; connect-src 'self' {rpc}; object-src 'none'; base-uri 'none'; \
                 frame-ancestors 'none'; form-action 'self'"
            ),
        );
    }
}

/// Changes must come from our own pages. Mail providers and mail programs are the two exceptions, and
/// both carry a signature instead.
fn same_origin(app: &Shared, request: &Request) -> bool {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let path = request.uri().path();
    let exempt = path.starts_with("/v1/unsubscribe/") || path == "/v1/mail/events";
    let origin = request.headers().get(header::ORIGIN).and_then(|o| o.to_str().ok());
    safe || exempt || origin == Some(app.config.origin.as_str())
}

pub async fn guard(State(app): State<Shared>, mut request: Request, next: Next) -> Response {
    let renewed: Arc<OnceLock<Renewed>> = Arc::default();
    request.extensions_mut().insert(renewed.clone());
    let from = client(&app, &request);
    request.extensions_mut().insert(Origin(from));
    let started = Instant::now();
    let id = keyring::id("r_").unwrap_or_else(|_| "r_".into());
    let path = request.uri().path().to_string();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "(files)".to_string(), |m| m.as_str().to_string());
    let host = request.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default();
    let origin_host = app.config.origin.split_once("://").map_or("", |(_, h)| h);
    let known = local_name(host) || host == origin_host || app.config.public_hosts.iter().any(|n| n == host);
    let guessing = ["/v1/auth/", "/v1/invitations/", "/v1/check", "/v1/sample/pay"].iter().any(|p| path.starts_with(p));

    let mut response = if !known {
        not_allowed("this service does not answer to that name").code("wrong_host").into_response()
    } else if !same_origin(&app, &request) {
        not_allowed("this change did not come from our own pages").code("wrong_origin").into_response()
    } else if !app.counters.allow(from, guessing) {
        slow_down("too many requests, try again in a minute").into_response()
    } else {
        next.run(request).await
    };

    if let Some(renewed) = renewed.get() {
        response.headers_mut().append(header::SET_COOKIE, renewed.0.clone());
    }
    headers(&app, &path, &mut response);
    set(&mut response, "x-request-id", &id);
    let status = response.status().as_u16();
    let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
    app.counters.count(&route, status, micros);
    if path.starts_with("/v1/") || status >= 400 {
        log::line("request", json!({"id": id, "route": route, "status": status, "us": micros}));
    }
    response
}
