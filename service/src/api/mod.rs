//! The routes of `docs/INTERFACES.md`, section 4.

mod applications;
mod auth;
mod bundles;
mod companies;
mod drafts;
pub mod error;
mod export;
mod files;
mod guard;
mod inbox;
mod invitations;
mod live;
mod me;
mod members;
mod misc;
mod money;
mod papers;
mod project_invitations;
mod projects;
mod proof;
mod public;
mod sample;
pub mod session;
mod wallet;

use std::sync::{Arc, RwLock};

use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, patch, post},
    Router,
};
use rusqlite::{Connection, Params};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Notify;
use tower_http::services::{ServeDir, ServeFile};

pub use guard::{local_name, Counters};

use crate::{chain::Chain, config::Config, live::Pulse, push::Vapid, sponsor::Sponsor, store::Store};

/// What the jobs last saw, for status, readiness and metrics.
#[derive(Clone, Default, Debug)]
pub struct Health {
    pub follower_at: u64,
    pub lag_ledgers: u64,
    pub ledger_age: u64,
    pub sponsor_ok: bool,
    pub sponsor_xlm: u64,
    pub gaps: u64,
}

pub struct App {
    pub config: Config,
    pub chain: Chain,
    pub store: Arc<Store>,
    pub sponsor: Arc<Sponsor>,
    pub site_wasm: String,
    pub sample_site: String,
    /// Encrypts files and signs unsubscribe links.
    pub key: [u8; 32],
    pub mail_secret: Option<[u8; 32]>,
    pub counters: Counters,
    pub health: RwLock<Health>,
    /// Told when there is something to send or follow.
    pub wake: Notify,
    /// Told when something new is stored: the live streams look again.
    pub pulse: Pulse,
    pub vapid: Vapid,
    /// The press of the front page.
    pub sample: Arc<crate::sample::Sample>,
}

impl App {
    pub fn health(&self) -> Health {
        self.health.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn note_health(&self, change: impl FnOnce(&mut Health)) {
        change(&mut self.health.write().unwrap_or_else(|p| p.into_inner()));
    }
}

pub type Shared = Arc<App>;

/// Rows of a query whose one column is a JSON object.
pub fn rows(db: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<Vec<Value>> {
    let mut query = db.prepare(sql)?;
    let found = query.query_map(params, |r| {
        let text: String = r.get(0)?;
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    })?;
    found.collect()
}

/// `?limit=50&after=<id>`
#[derive(Deserialize, Default)]
pub struct Page {
    limit: Option<usize>,
    after: Option<String>,
}

impl Page {
    /// A page of items ordered by their id, and the id to continue after.
    pub fn cut<T>(
        &self,
        items: impl Iterator<Item = T>,
        id: impl Fn(&T) -> &String,
    ) -> (Vec<T>, Option<String>) {
        let limit = self.limit.unwrap_or(50).clamp(1, 100);
        let mut page: Vec<T> = items
            .filter(|item| self.after.as_ref().is_none_or(|after| id(item) > after))
            .take(limit + 1)
            .collect();
        let more = page.len() > limit;
        page.truncate(limit);
        let next = more.then(|| page.last().map(|item| id(item).clone())).flatten();
        (page, next)
    }
}

fn people() -> Router<Shared> {
    Router::new()
        .route("/v1/auth/code", post(auth::code))
        .route("/v1/auth/verify", post(auth::verify))
        .route("/v1/auth/passkey/options", post(auth::options))
        .route("/v1/auth/passkey/verify", post(auth::passkey))
        .route("/v1/auth/logout", post(auth::logout))
        .route("/v1/me", get(me::me).patch(me::rename).delete(me::delete))
        .route("/v1/me/passkeys", post(me::add_passkey))
        .route("/v1/me/passkeys/{id}", delete(me::remove_passkey))
        .route("/v1/me/sessions", delete(me::end_all))
        .route("/v1/me/sessions/{id}", delete(me::end_session))
        .route("/v1/me/export", get(me::export))
        .route("/v1/me/notifications", get(me::notifications).put(me::set_notifications))
        .route("/v1/me/calendar", post(me::calendar_address))
        .route("/v1/me/money", get(wallet::money))
        .route("/v1/me/push", post(wallet::subscribe).delete(wallet::unsubscribe))
        .route("/v1/live", get(live::stream))
}

fn companies() -> Router<Shared> {
    Router::new()
        .route("/v1/companies", post(companies::create))
        .route("/v1/companies/{id}", get(companies::one).patch(companies::update))
        .route("/v1/companies/{id}/account", post(companies::set_account))
        .route("/v1/companies/{id}/test-money", post(companies::test_money))
        .route("/v1/companies/{id}/export.zip", get(export::company))
        .route("/v1/companies/{id}/members", post(members::invite))
        .route("/v1/companies/{id}/members/{user}", patch(members::set_role).delete(members::remove))
        .route("/v1/companies/{id}/devices/{passkey}/approve", post(members::approve_device))
        .route("/v1/companies/{id}/signers", post(members::add_signer))
        .route("/v1/companies/{id}/signers/{passkey}", delete(members::remove_signer))
}

fn projects() -> Router<Shared> {
    Router::new()
        .route("/v1/projects", get(projects::list).post(projects::create))
        .route("/v1/projects/{id}", get(projects::one).patch(projects::update))
        .route("/v1/preview", post(projects::preview_route))
        .route("/v1/projects/{id}/opened", post(projects::opened))
        .route("/v1/projects/{id}/lots", post(drafts::create))
        .route("/v1/projects/{id}/lots/{draft}", patch(drafts::update).delete(drafts::delete))
        .route("/v1/projects/{id}/lots/{draft}/sent", post(drafts::sent))
        .route("/v1/projects/{id}/contracts/{lot}/objection", post(drafts::object))
        .route("/v1/projects/{id}/invitations", post(project_invitations::create))
        .route("/v1/invitations/{token}", get(invitations::show).delete(invitations::withdraw))
        .route("/v1/invitations/{token}/accept", post(invitations::accept))
        .route("/v1/invitations/{token}/decline", post(invitations::decline))
        .route("/v1/invitations/{token}/resend", post(invitations::resend))
        .route("/v1/inbox", get(inbox::get))
        .route("/v1/projects/{id}/applications", get(applications::list))
        .route("/v1/projects/{id}/payments", get(applications::payments))
        .route("/v1/projects/{id}/payments/{file}", get(papers::payment))
        .route("/v1/projects/{id}/statement.pdf", get(papers::statement))
        .route("/v1/projects/{id}/certificates/{file}", get(papers::certificate))
        .route("/v1/projects/{id}/claims/{file}", get(papers::claim))
        .route("/v1/bundles", post(bundles::create))
        .route("/v1/bundles/{doc}", get(bundles::one))
        .route("/v1/files/{id}", get(files::download).delete(files::delete))
}

fn open() -> Router<Shared> {
    Router::new()
        .route("/v1/config", get(misc::about))
        .route("/v1/sample", get(sample::one))
        .route("/v1/sample/pay", post(sample::pay))
        .route("/v1/status", get(misc::status))
        .route("/healthz", get(misc::healthz))
        .route("/readyz", get(misc::readyz))
        .route("/metrics", get(misc::metrics))
        .route("/v1/calendar/{file}", get(misc::feed))
        .route("/v1/unsubscribe/{token}", get(misc::unsubscribe_page).post(misc::unsubscribe))
        .route("/v1/mail/events", post(misc::mail_events))
        .route("/v1/check", post(public::check))
        .route("/v1/proof/{site}", get(proof::newest))
        .route("/v1/proof/{site}/{seq}", get(proof::one))
        .route("/v1/sites/{site}", get(public::one))
        .route("/v1/sites/{site}/entries", get(public::entries))
        .route("/v1/sites/{site}/calendar", get(public::calendar))
        .route("/v1/sites/{site}/calendar.ics", get(public::calendar_file))
        .route("/v1/sites/{site}/statement.json", get(public::statement_json))
        .route("/v1/sponsor", post(money::sponsor))
        .route("/v1/submissions", get(money::list))
        .route("/v1/submissions/{hash}", get(money::one))
}

pub fn router(app: Shared) -> Router {
    let index = format!("{}/index.html", app.config.app_dir);
    let files = ServeDir::new(&app.config.app_dir).fallback(ServeFile::new(index));
    let upload = Router::new()
        .route("/v1/files", post(files::upload))
        .layer(DefaultBodyLimit::max(files::FILE_BYTES + 1));
    Router::new()
        .merge(people())
        .merge(companies())
        .merge(projects())
        .merge(open())
        .route("/v1/{*rest}", get(|| async { error::not_found("there is no such route") }))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .merge(upload)
        .fallback_service(files)
        .layer(middleware::from_fn_with_state(app.clone(), guard::guard))
        .with_state(app)
}
