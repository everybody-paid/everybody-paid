//! Configuration, health, metrics, the calendar feed, unsubscribing and what the mail provider reports.

use axum::{
    body::Bytes,
    extract::{ConnectInfo, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::SocketAddr;

use super::{
    error::{bad, not_allowed, not_found, Answer, Result},
    files::{FILES_PER_BUNDLE, FILE_BYTES},
    Shared,
};
use crate::{calendar, config, mail, keyring, sponsor::now, views};

pub async fn about(State(app): State<Shared>) -> Json<Value> {
    Json(json!({
        "network": "testnet",
        "passphrase": config::PASSPHRASE,
        "rpc": app.config.rpc.split(',').next().unwrap_or_default(),
        "explorer": config::EXPLORER,
        "factory": app.config.factory,
        "site_wasm": app.site_wasm,
        "tokens": [{"address": config::USDC, "currency": "USD", "name": "USDC (test money)", "decimals": config::DECIMALS}],
        "account_wasm": config::ACCOUNT_WASM,
        "webauthn_verifier": config::WEBAUTHN_VERIFIER,
        "sponsor": app.sponsor.key.address,
        "origin": app.config.origin,
        "rpId": app.config.rp_id(),
        "secondsPerDay": app.config.seconds_per_day,
        "sampleSite": crate::sample::Sample::site(&app.store).ok().flatten().unwrap_or_else(|| app.sample_site.clone()),
        "limits": {"fileBytes": FILE_BYTES, "filesPerBundle": FILES_PER_BUNDLE, "companiesPerPayment": 32},
        "vapidPublicKey": app.vapid.public_key(),
    }))
}

/// The process runs and its store answers.
pub async fn healthz(State(app): State<Shared>) -> StatusCode {
    let ok = app.store.db.lock().query_row("SELECT 1", [], |_| Ok(())).is_ok();
    if ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

/// Ready for users: the store answers and the chain was followed in the last minute.
pub async fn readyz(State(app): State<Shared>) -> StatusCode {
    let fresh = now().saturating_sub(app.health().follower_at) < 60;
    if fresh {
        healthz(State(app)).await
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

pub async fn status(State(app): State<Shared>) -> Answer {
    let health = app.health();
    let (waiting, failed, tested): (u32, u32, Option<String>) = {
        let db = app.store.db.lock();
        (
            db.query_row("SELECT COUNT(*) FROM outbox WHERE state IN ('queued','sending')", [], |r| {
                r.get(0)
            })?,
            db.query_row(
                "SELECT COUNT(*) FROM outbox WHERE state='failed' AND created>?1",
                [now() as i64 - 86_400],
                |r| r.get(0),
            )?,
            db.query_row("SELECT value FROM meta WHERE name='restore_tested'", [], |r| r.get(0))
                .optional()?,
        )
    };
    let network_ok = health.ledger_age < 60 && now().saturating_sub(health.follower_at) < 60;
    let backup = app.store.meta("backup_at")?.and_then(|v| v.parse::<u64>().ok());
    Ok(Json(json!({
        "ok": network_ok && health.sponsor_ok && health.lag_ledgers < 100,
        "asOf": now(),
        "network": {"ok": network_ok, "ledgerAgeSeconds": health.ledger_age},
        "follower": {"lag": health.lag_ledgers, "gaps": health.gaps},
        "mail": {"waiting": waiting, "failed": failed},
        "sponsor": {"ok": health.sponsor_ok},
        "backup": {"lastAt": backup, "restoreTestedAt": tested.and_then(|v| v.parse::<u64>().ok())},
    })))
}

/// Counters for Prometheus, from this machine or with the token.
pub async fn metrics(
    State(app): State<Shared>,
    headers: HeaderMap,
    peer: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
) -> Result<Response> {
    let token = &app.config.metrics_token.0;
    let bearer = headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok());
    let by_token = !token.is_empty() && bearer == Some(format!("Bearer {token}").as_str());
    let local = !app.config.trust_proxy && peer.is_some_and(|p| p.0 .0.ip().is_loopback());
    if !by_token && !local {
        return Err(not_allowed("metrics are for this machine"));
    }
    let health = app.health();
    let mut out = app.counters.render();
    out += &format!(
        "holdback_follower_lag_ledgers {}\nholdback_ledger_age_seconds {}\nholdback_sponsor_balance_xlm {}\n\
         holdback_record_gaps {}\n",
        health.lag_ledgers, health.ledger_age, health.sponsor_xlm, health.gaps
    );
    Ok(([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], out).into_response())
}

/// Every date of every project of the user's companies.
pub async fn feed(State(app): State<Shared>, Path(file): Path<String>) -> Result<Response> {
    let missing = || not_found("there is no such calendar");
    let token = file.strip_suffix(".ics").ok_or_else(missing)?;
    let user: Option<String> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT user FROM calendar_tokens WHERE token_hash=?1",
            [keyring::sha(token.as_bytes())],
            |r| r.get(0),
        )
        .optional()?;
    let user = user.ok_or_else(missing)?;
    let companies: Vec<String> = {
        let db = app.store.db.lock();
        let mut query = db.prepare("SELECT company FROM members WHERE user=?1")?;
        let rows = query.query_map([&user], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        rows
    };
    let mut out: Option<String> = None;
    let mut seen = std::collections::BTreeSet::new();
    let mut events = Vec::new();
    for company in &companies {
        for id in views::projects_of(&app.store, company)? {
            let Some(project) = views::load(&app.store, &id)? else { continue };
            let Some(snapshot) = &project.snapshot else { continue };
            let sight = project.sight(company);
            let visible: Vec<_> = calendar::of(snapshot)
                .into_iter()
                .filter(|e| sight.lots.contains(&e.lot) && seen.insert((id.clone(), e.lot, e.what, e.at)))
                .collect();
            events.push((project.site.clone().unwrap_or_default(), project.name.clone(), visible));
        }
    }
    for (site, name, list) in events {
        let one = calendar::ics(&site, &name, &list, now());
        out = Some(match out {
            None => one,
            Some(all) => {
                let inner = one.split_once("BEGIN:VEVENT").map_or(String::new(), |(_, rest)| {
                    format!("BEGIN:VEVENT{rest}").replace("END:VCALENDAR\r\n", "")
                });
                all.replace("END:VCALENDAR\r\n", &format!("{inner}END:VCALENDAR\r\n"))
            }
        });
    }
    let body = out.unwrap_or_else(|| calendar::ics("", "", &[], now()));
    Ok(([(header::CONTENT_TYPE, "text/calendar; charset=utf-8")], body).into_response())
}

fn unsubscriber(app: &Shared, token: &str) -> Result<String> {
    let bad_link = || not_found("this link does not work");
    let (user, signature) = token.split_once('.').ok_or_else(bad_link)?;
    let signature = keyring::unb64(signature).ok_or_else(bad_link)?;
    if !keyring::signed(&app.key, format!("unsubscribe:{user}").as_bytes(), &signature) {
        return Err(bad_link());
    }
    Ok(user.to_string())
}

fn page(body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width\"><title>Everybody Paid mail</title><body>{body}</body></html>"
    ))
}

/// Opening the link changes nothing: mail scanners open links.
pub async fn unsubscribe_page(State(app): State<Shared>, Path(token): Path<String>) -> Result<Html<String>> {
    unsubscriber(&app, &token)?;
    Ok(page("<p>Stop reminders and activity mail from Everybody Paid?</p><form method=\"post\"><button>Stop them</button></form>"))
}

pub async fn unsubscribe(State(app): State<Shared>, Path(token): Path<String>) -> Result<Html<String>> {
    let user = unsubscriber(&app, &token)?;
    app.store.db.lock().execute("INSERT OR REPLACE INTO preferences VALUES (?1,0,0)", [&user])?;
    Ok(page("<p>Done. Sign-in codes and invitations still arrive.</p>"))
}

#[derive(Deserialize)]
struct Report {
    r#type: String,
    email: String,
}

pub async fn mail_events(State(app): State<Shared>, headers: HeaderMap, body: Bytes) -> Result<StatusCode> {
    let secret = app.mail_secret.as_ref().ok_or_else(|| not_found("there is no such route"))?;
    let signature = headers
        .get("x-holdback-signature")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| hex::decode(h.trim_start_matches("sha256=")).ok())
        .unwrap_or_default();
    if !keyring::signed(secret, &body, &signature) {
        return Err(not_allowed("the signature does not fit"));
    }
    let report: Report = serde_json::from_slice(&body).map_err(|_| bad("not a report"))?;
    if matches!(report.r#type.as_str(), "bounce" | "complaint") {
        let address = report.email.trim().to_lowercase();
        mail::suppress(&app.store, &address, &report.r#type, &now().to_string(), now())?;
    }
    Ok(StatusCode::NO_CONTENT)
}
