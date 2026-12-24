//! A company's money across its projects, and the phones that are woken when some arrives.

use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{
    error::{bad, not_found, Answer, Body, Result},
    projects::{self, As},
    session::Session,
    Shared,
};
use crate::{
    follow,
    forecast::{self, Money},
    push,
    sponsor::now,
    views,
};

/// `GET /v1/me/money?companyId=`. Without a company: all the user's companies together, which is what
/// the service worker asks after a push.
pub async fn money(State(app): State<Shared>, session: Session, Query(query): Query<As>) -> Answer {
    let mine = projects::companies_of(&app, &session)?;
    if query.company_id.as_ref().is_some_and(|wanted| !mine.contains(wanted)) {
        return Err(not_found("there is no such company"));
    }
    let at = now();
    let mut money = Money::default();
    let mut read = 0;
    for company in mine.iter().filter(|c| query.company_id.as_ref().is_none_or(|w| w == *c)) {
        let account: Option<Option<String>> = app
            .store
            .db
            .lock()
            .query_row("SELECT account FROM companies WHERE id=?1", [company], |r| r.get(0))
            .optional()?;
        let Some(account) = account.flatten() else { continue };
        for id in views::projects_of(&app.store, company)? {
            let Some(mut project) = views::load(&app.store, &id)? else { continue };
            let Some(site) = project.site.clone() else { continue };
            // A view that may be a minute old is read again, a few per request.
            if at.saturating_sub(project.read_at) > 60 && read < 5 {
                read += 1;
                if follow::refresh_soon(&app.chain, &app.store, &site).await.is_ok() {
                    project = views::load(&app.store, &id)?.unwrap_or(project);
                }
            }
            let entries = app.store.entries(&site, 0)?;
            forecast::add(&mut money, &project, &account, &entries, at);
        }
    }
    forecast::sort(&mut money);
    let mut out = serde_json::to_value(money)?;
    out["asOf"] = json!(at);
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct Endpoint {
    endpoint: String,
}

pub async fn subscribe(
    State(app): State<Shared>,
    session: Session,
    Body(body): Body<Endpoint>,
) -> Result<StatusCode> {
    session.strong()?;
    if !push::allowed(&body.endpoint) {
        return Err(bad("this browser's push service is not one we can reach").field("endpoint"));
    }
    push::subscribe(&app.store, &session.user, &body.endpoint, now())?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn unsubscribe(
    State(app): State<Shared>,
    session: Session,
    Body(body): Body<Endpoint>,
) -> Result<StatusCode> {
    session.strong()?;
    app.store
        .db
        .lock()
        .execute("DELETE FROM push WHERE endpoint=?1 AND user=?2", params![body.endpoint, session.user])?;
    Ok(StatusCode::NO_CONTENT)
}
