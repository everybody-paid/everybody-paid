//! Statement, certificate and claim record of a project, with the companies' names.

use std::collections::BTreeSet;

use axum::{
    extract::{Path, Query, State},
    http::header::{CONTENT_DISPOSITION, CONTENT_TYPE},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use super::{
    applications,
    error::{not_found, Result},
    projects, public,
    session::Session,
    Shared,
};
use crate::{papers, payment::Payment, views::Project};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    lot: Option<u32>,
    company_id: Option<String>,
}

struct Ready {
    project: Project,
    company: String,
    site: String,
}

async fn ready(app: &Shared, session: &Session, id: &str, company: Option<&str>) -> Result<Ready> {
    let (mut project, company) = projects::open(app, session, id, company)?;
    let site = project.site.clone().ok_or_else(|| not_found("the site is not open yet"))?;
    project.snapshot = Some(public::snapshot(app, &site).await?);
    Ok(Ready { project, company, site })
}

fn pdf(name: &str, body: Vec<u8>) -> Response {
    let disposition = format!("attachment; filename=\"{name}\"");
    ([(CONTENT_TYPE, "application/pdf".to_string()), (CONTENT_DISPOSITION, disposition)], body)
        .into_response()
}

pub async fn statement(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Query(ask): Query<Ask>,
) -> Result<Response> {
    let ready = ready(&app, &session, &id, ask.company_id.as_deref()).await?;
    let sight = ready.project.sight(&ready.company);
    if ask.lot.is_some_and(|lot| !sight.lots.contains(&lot)) {
        return Err(not_found("there is no such contract"));
    }
    let snapshot = ready.project.snapshot.clone().unwrap_or_default();
    let entries = app.store.entries(&ready.site, 0)?;
    let names = |account: &str| ready.project.name_of(account);
    let only = |lot: u32| ask.lot.map_or(sight.lots.contains(&lot), |one| one == lot);
    let view = papers::View { title: &ready.project.name, names: &names, only: &only };
    let body = papers::statement(&snapshot, &entries, &view)?.finish()?;
    Ok(pdf("statement.pdf", body))
}

pub async fn certificate(
    State(app): State<Shared>,
    session: Session,
    Path((id, file)): Path<(String, String)>,
    Query(ask): Query<Ask>,
) -> Result<Response> {
    let missing = || not_found("there is no certificate with that number");
    let seq: u32 = file.strip_suffix(".pdf").and_then(|n| n.parse().ok()).ok_or_else(missing)?;
    let ready = ready(&app, &session, &id, ask.company_id.as_deref()).await?;
    let entries = app.store.entries(&ready.site, 0)?;
    let lot = entries.iter().find(|s| s.entry.seq == seq).map(|s| s.entry.lot).ok_or_else(missing)?;
    if !ready.project.sight(&ready.company).lots.contains(&lot) {
        return Err(missing());
    }
    let snapshot = ready.project.snapshot.clone().unwrap_or_default();
    let names = |account: &str| ready.project.name_of(account);
    let view = papers::View { title: &ready.project.name, names: &names, only: &|l| l == lot };
    let body = papers::certificate(&snapshot, &entries, seq, &view).map_err(|_| missing())?.finish()?;
    Ok(pdf("certificate.pdf", body))
}

/// The progress by trade that was signed with each application in this payment, as far as the reader may
/// see the contracts.
fn trades(app: &Shared, ready: &Ready, seq: u32, sees: &BTreeSet<u32>) -> Result<Vec<papers::Trade>> {
    let entries = app.store.entries(&ready.site, 0)?;
    let mut out = Vec::new();
    for &lot in sees {
        // The application that was paid: the newest one signed before the payment.
        let applied = entries
            .iter()
            .rev()
            .map(|s| &s.entry)
            .find(|e| e.seq < seq && e.lot == lot && e.kind == "applied");
        let Some(applied) = applied else { continue };
        let doc =
            app.store.application_doc(&ready.site, &applied.doc)?.unwrap_or_else(|| applied.doc.clone());
        let manifest = applications::manifest(app, &ready.project.id, lot, &doc)?;
        for line in manifest["lines"].as_array().into_iter().flatten() {
            out.push(papers::Trade {
                lot,
                trade: line["trade"].as_str().unwrap_or_default().to_string(),
                percent: line["percentDone"].as_f64().unwrap_or(0.0),
                amount: line["amount"].as_str().and_then(|a| a.parse().ok()).unwrap_or(0),
            });
        }
    }
    Ok(out)
}

/// `/v1/projects/{id}/payments/{seq}.pdf`
pub async fn payment(
    State(app): State<Shared>,
    session: Session,
    Path((id, file)): Path<(String, String)>,
    Query(ask): Query<Ask>,
) -> Result<Response> {
    let missing = || not_found("there is no payment with that number");
    let seq: u32 = file.strip_suffix(".pdf").and_then(|n| n.parse().ok()).ok_or_else(missing)?;
    let ready = ready(&app, &session, &id, ask.company_id.as_deref()).await?;
    let sees = applications::own_and_below(&ready.project, &ready.company);
    let entries = app.store.entries(&ready.site, 0)?;
    let stored = entries
        .iter()
        .find(|s| s.entry.seq == seq)
        .filter(|s| Payment::of(&s.entry).is_some_and(|p| p.touches(|lot| sees.contains(&lot))))
        .ok_or_else(missing)?;
    let snapshot = ready.project.snapshot.clone().unwrap_or_default();
    let trades = trades(&app, &ready, seq, &sees)?;
    let names = |account: &str| ready.project.name_of(account);
    let only = |lot: u32| sees.contains(&lot);
    let view = papers::View { title: &ready.project.name, names: &names, only: &only };
    let body = papers::payment(&snapshot, stored, &trades, &view)?.finish()?;
    Ok(pdf("payment.pdf", body))
}

pub async fn claim(
    State(app): State<Shared>,
    session: Session,
    Path((id, file)): Path<(String, String)>,
    Query(ask): Query<Ask>,
) -> Result<Response> {
    let missing = || not_found("there is no claim with that number");
    let case: u32 = file.strip_suffix(".pdf").and_then(|n| n.parse().ok()).ok_or_else(missing)?;
    let ready = ready(&app, &session, &id, ask.company_id.as_deref()).await?;
    let snapshot = ready.project.snapshot.clone().unwrap_or_default();
    let found =
        snapshot["cases"].as_array().into_iter().flatten().find(|c| c["id"].as_u64() == Some(case.into()));
    let lot = found.and_then(|c| c["lot"].as_u64()).map(|l| l as u32).ok_or_else(missing)?;
    if !ready.project.sight(&ready.company).lots.contains(&lot) {
        return Err(missing());
    }
    let entries = app.store.entries(&ready.site, 0)?;
    // The words behind each signature, for those who may read this contract's files.
    let notes: Vec<(String, String)> = if ready.project.sight(&ready.company).files.contains(&lot) {
        let db = app.store.db.lock();
        let mut query = db.prepare("SELECT doc, note FROM bundles WHERE project=?1 AND lot=?2")?;
        let rows = query.query_map(rusqlite::params![id, lot], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    } else {
        vec![]
    };
    let names = |account: &str| ready.project.name_of(account);
    let view = papers::View { title: &ready.project.name, names: &names, only: &|l| l == lot };
    let body = papers::claim(&snapshot, &entries, case, &notes, &view)?.finish()?;
    Ok(pdf("claim.pdf", body))
}
