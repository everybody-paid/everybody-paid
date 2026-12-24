//! What anybody may read: chain data only, never a name, a file or who has an address on which site.

use axum::{
    extract::{Path, Query, State},
    http::header::CONTENT_TYPE,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    error::{bad, incomplete, not_found, Answer, Body, Result},
    Shared,
};
use crate::{calendar as dates, config, follow, record::Statement, scval, sponsor::now, text, verify};

/// The site as the chain had it at most a few seconds ago. A site the factory knows but we do not yet is
/// taken in. Without the network the last view is given, with its time in `readAt`.
pub async fn snapshot(app: &Shared, site: &str) -> Result<Value> {
    let unknown = || not_found("no site of this factory has that address");
    if !site.starts_with('C') || scval::address(site).is_err() {
        return Err(unknown());
    }
    if !app.store.has_site(site)? {
        if !app.chain.is_site(&app.config.factory, site).await? {
            return Err(unknown());
        }
        app.store.commit(&[site.to_string()], &[], None)?;
    }
    let held = app.store.snapshot(site)?;
    let age = held.as_ref().and_then(|s| s["readAt"].as_u64()).map(|at| now().saturating_sub(at));
    if let (Some(view), Some(true)) = (&held, age.map(|a| a <= 5)) {
        return Ok(view.clone());
    }
    match follow::refresh_soon(&app.chain, &app.store, site).await {
        Ok(fresh) => Ok(fresh),
        Err(error) => held.ok_or_else(|| error.into()),
    }
}

pub async fn one(State(app): State<Shared>, Path(site): Path<String>) -> Answer {
    Ok(Json(snapshot(&app, &site).await?))
}

pub fn statement(app: &Shared, site: &str, snapshot: &Value) -> Result<Statement> {
    if snapshot["complete"] != json!(true) {
        return Err(incomplete(
            "entries are missing from this service, so no checkable statement can be given",
        ));
    }
    Ok(Statement {
        about: "Written by the holdback service".into(),
        network: config::PASSPHRASE.into(),
        site: site.into(),
        terms: serde_json::from_value(snapshot["terms"].clone())?,
        entries: app.store.entries(site, 0)?.into_iter().map(|s| s.entry).collect(),
        tip: snapshot["state"]["tip"].as_str().unwrap_or_default().into(),
    })
}

pub async fn statement_json(State(app): State<Shared>, Path(site): Path<String>) -> Answer {
    let snapshot = snapshot(&app, &site).await?;
    Ok(Json(serde_json::to_value(statement(&app, &site, &snapshot)?)?))
}

#[derive(Deserialize)]
pub struct After {
    #[serde(default)]
    after: u32,
}

pub async fn entries(
    State(app): State<Shared>,
    Path(site): Path<String>,
    Query(query): Query<After>,
) -> Answer {
    if !app.store.has_site(&site)? {
        snapshot(&app, &site).await?;
    }
    let list = app
        .store
        .entries(&site, query.after)?
        .into_iter()
        .take(500)
        .map(|stored| {
            let e = &stored.entry;
            let amounts: Vec<String> = e.amounts.iter().map(i128::to_string).collect();
            json!({
                "seq": e.seq, "at": e.at.to_string(), "kind": e.kind, "lot": e.lot, "by": e.by,
                "amounts": amounts, "doc": e.doc, "tx": stored.tx, "text": text::sentence(e),
            })
        })
        .collect();
    Ok(Json(Value::Array(list)))
}

pub async fn calendar(State(app): State<Shared>, Path(site): Path<String>) -> Answer {
    let snapshot = snapshot(&app, &site).await?;
    Ok(Json(serde_json::to_value(dates::of(&snapshot))?))
}

#[derive(Deserialize)]
pub struct Wanted {
    doc: Option<String>,
}

/// The same check as `holdback verify`. With `?doc=<hash>` it also says which entries carry that file.
pub async fn check(
    State(app): State<Shared>,
    Query(wanted): Query<Wanted>,
    Body(file): Body<Value>,
) -> Answer {
    let file: Statement = serde_json::from_value(file).map_err(|_| bad("that is not a statement.json"))?;
    if file.entries.len() > 20_000 {
        return Err(bad("too many entries"));
    }
    let (ok, mut lines) = match verify::statement(&app.chain, &app.config.factory, &file).await {
        Ok(lines) => (true, lines),
        Err(error) if error.to_string().contains("does not answer") => return Err(error.into()),
        Err(error) => (false, vec![error.to_string()]),
    };
    if let Some(doc) = wanted.doc {
        let found: Vec<String> =
            file.entries.iter().filter(|e| e.doc == doc).map(|e| e.seq.to_string()).collect();
        lines.push(if found.is_empty() {
            "No entry of this statement carries that file.".into()
        } else {
            format!("Entry {} carries the hash of that file.", found.join(", "))
        });
    }
    Ok(Json(json!({"ok": ok, "lines": lines})))
}

pub async fn calendar_file(State(app): State<Shared>, Path(site): Path<String>) -> Result<impl IntoResponse> {
    let snapshot = snapshot(&app, &site).await?;
    let title = snapshot["terms"]["title"].as_str().unwrap_or_default();
    let file = dates::ics(&site, title, &dates::of(&snapshot), now());
    Ok(([(CONTENT_TYPE, "text/calendar; charset=utf-8")], file))
}
