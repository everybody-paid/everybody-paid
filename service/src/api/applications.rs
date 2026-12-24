//! The applications for payment of a project and the payments made from them, as one company may see
//! them: the client the whole tree, a company its own contract and those below it.

use std::collections::BTreeSet;

use axum::{
    extract::{Path, Query, State},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use super::{
    error::{Answer, Result},
    projects::{self, As},
    session::Session,
    Shared,
};
use crate::{
    application::{self, Application},
    follow,
    payment::Payment,
    sponsor::now,
    store::Stored,
    views::{self, Project},
};

/// The contracts whose money a company may follow.
pub fn own_and_below(project: &Project, company: &str) -> BTreeSet<u32> {
    let account = project.companies.get(company).and_then(|c| c.account.as_deref());
    let client = project.client_now() == company;
    let mut seen = BTreeSet::new();
    // A contract is always offered after the one above it, so one pass in the order of numbers will do.
    for lot in project.chain_lots() {
        let Some(id) = lot["id"].as_u64().and_then(|n| u32::try_from(n).ok()) else { continue };
        let below = lot["parent"].as_u64().is_some_and(|p| seen.contains(&(p as u32)));
        if client || below || (account.is_some() && lot["terms"]["payee"].as_str() == account) {
            seen.insert(id);
        }
    }
    seen
}

/// The project with a view of the chain that is a few seconds old at most, if the network answers.
pub async fn current(
    app: &Shared,
    session: &Session,
    id: &str,
    wanted: Option<&str>,
) -> Result<(Project, String)> {
    let (mut project, company) = projects::open(app, session, id, wanted)?;
    if let Some(site) = project.site.clone() {
        if now().saturating_sub(project.read_at) > 5 {
            match follow::refresh_soon(&app.chain, &app.store, &site).await {
                Ok(_) => project = views::load(&app.store, id)?.unwrap_or(project),
                Err(error) => crate::log::problem("refresh", &format!("{error:#}")),
            }
        }
    }
    Ok((project, company))
}

/// The progress by trade, the reasons for leaving somebody out, and the note: what was signed with it.
pub fn manifest(app: &Shared, project: &str, lot: u32, doc: &str) -> Result<Value> {
    let text: Option<String> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT manifest FROM bundles WHERE doc=?1 AND project=?2 AND lot=?3 AND kind='application'",
            params![doc, project, lot],
            |r| r.get(0),
        )
        .optional()?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
}

fn view(app: &Shared, project: &Project, all: &[Application], one: &Application, at: u64) -> Result<Value> {
    let lot = project.lot(one.lot).cloned().unwrap_or_default();
    let parent = lot["parent"].as_u64().and_then(|p| u32::try_from(p).ok());
    let company = |account: &Value| account.as_str().and_then(|a| project.by_account(a));
    let manifest = manifest(app, &project.id, one.lot, &one.doc)?;
    let left_out: Vec<Value> = one
        .left_out
        .iter()
        .map(|below| json!({"lot": below, "reason": manifest["reasons"][below.to_string()]}))
        .collect();
    // Applications below that arrived after this one was signed: neither in it nor left out.
    let came_later: Vec<u32> = all
        .iter()
        .filter(|a| one.live(at) && a.live(at) && !one.includes(a.lot) && !one.left_out.contains(&a.lot))
        .filter(|a| project.lot(a.lot).and_then(|l| l["parent"].as_u64()) == Some(one.lot.into()))
        .map(|a| a.lot)
        .collect();
    let mut out = serde_json::to_value(one)?;
    out["state"] = json!(one.state_at(at));
    out["leftOut"] = json!(left_out);
    out["cameLater"] = json!(came_later);
    out["locked"] = json!(application::locked_by(all, parent, one.lot, at).is_some());
    out["lines"] = if manifest["lines"].is_array() { manifest["lines"].clone() } else { json!([]) };
    out["note"] = manifest["note"].clone();
    out["label"] = json!(project.labels.get(&one.lot));
    out["parentLot"] = json!(parent);
    out["ratePct"] = json!(lot["terms"]["rate_bps"].as_u64().map(|b| b as f64 / 100.0));
    for (name, account) in [("payee", &lot["terms"]["payee"]), ("payer", &lot["payer"])] {
        out[format!("{name}CompanyId")] = json!(company(account).map(|c| &c.id));
        out[format!("{name}Name")] = json!(company(account).map(|c| &c.name));
    }
    Ok(out)
}

pub async fn list(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Query(query): Query<As>,
) -> Answer {
    let (project, company) = current(&app, &session, &id, query.company_id.as_deref()).await?;
    let sees = own_and_below(&project, &company);
    let all = project.snapshot.as_ref().map(application::of).unwrap_or_default();
    let at = now();
    let items = all
        .iter()
        .filter(|a| sees.contains(&a.lot) && a.state != "paid")
        .map(|a| view(&app, &project, &all, a, at))
        .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({"items": items, "next": null})))
}

/// One payment with the names, cut down to the contracts the reader may follow.
pub fn payment_view(project: &Project, sees: &BTreeSet<u32>, stored: &Stored) -> Option<Value> {
    let entry = &stored.entry;
    let payment = Payment::of(entry)?;
    if !payment.touches(|lot| sees.contains(&lot)) {
        return None;
    }
    let companies: Vec<Value> = payment
        .lines
        .iter()
        .filter(|line| sees.contains(&line.lot))
        .map(|line| {
            let account = project.lot(line.lot).and_then(|l| l["terms"]["payee"].as_str());
            let company = account.and_then(|a| project.by_account(a));
            json!({
                "lot": line.lot, "label": project.labels.get(&line.lot),
                "companyId": company.map(|c| &c.id), "name": company.map(|c| &c.name),
                "gross": line.gross.to_string(), "holdback": line.holdback.to_string(),
                "fromAbove": line.from_above.to_string(), "cash": line.cash.to_string(),
                "waiting": !line.delivered, "bought": line.bought.to_string(),
            })
        })
        .collect();
    Some(json!({
        "seq": entry.seq, "at": entry.at, "tx": stored.tx, "lot": entry.lot, "number": payment.number,
        // The sum the payer signed is for those who see the contract he paid.
        "total": sees.contains(&entry.lot).then(|| payment.total.to_string()),
        "companyCount": payment.lines.len(), "companies": companies,
    }))
}

/// Newest first.
pub async fn payments(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Query(query): Query<As>,
) -> Answer {
    let (project, company) = current(&app, &session, &id, query.company_id.as_deref()).await?;
    let sees = own_and_below(&project, &company);
    let entries = match &project.site {
        Some(site) => app.store.entries(site, 0)?,
        None => Vec::new(),
    };
    let items: Vec<Value> =
        entries.iter().rev().filter_map(|e| payment_view(&project, &sees, e)).take(100).collect();
    Ok(Json(json!({"items": items, "next": null})))
}
