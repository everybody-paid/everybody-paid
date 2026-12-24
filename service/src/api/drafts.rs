//! A contract prepared by its payer before he signs `offer_lot`, and checked like the contract checks it.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    error::{bad, changed, mismatch, not_allowed, not_found, slow_down, text, Answer, ApiError, Body, Result},
    projects::{self, doc, NO_DOC},
    session::Session,
    Shared,
};
use crate::{
    follow, keyring, mail, preview,
    sponsor::now,
    views::{Draft, Project},
};

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Terms {
    parent_lot: Option<u32>,
    label: String,
    payee_company_id: String,
    certifier_company_id: String,
    rate_pct: f64,
    first_pct: f64,
    defects_days: u64,
    long_stop: u64,
    #[serde(default)]
    agreement_doc: String,
    version: Option<u32>,
}

/// The stored form, after every check the service can make before the chain makes them.
fn checked(app: &Shared, project: &Project, payer: &str, terms: &Terms) -> Result<Value> {
    let label = text(&terms.label, "label", 120)?;
    if label.len() > 64 {
        return Err(bad("a label has at most 64 bytes").field("label"));
    }
    let share =
        |p: f64, field| preview::bps(p).ok_or_else(|| bad("a percentage with two decimals").field(field));
    let lot = preview::Lot {
        defects_days: terms.defects_days,
        long_stop: terms.long_stop,
        rate_bps: share(terms.rate_pct, "ratePct")?,
        first_bps: share(terms.first_pct, "firstPct")?,
    };
    if let Some((field, why)) = lot.refused(now(), app.config.seconds_per_day) {
        return Err(bad(why).field(field));
    }
    if let Some(parent) = terms.parent_lot {
        let above =
            project.lot(parent).ok_or_else(|| mismatch("there is no contract above").field("parentLot"))?;
        let number = |v: &Value| v.as_str().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        if !matches!(above["status"].as_u64(), Some(1..=3)) {
            return Err(mismatch("the contract above is not running").field("parentLot"));
        }
        if above["depth"].as_u64().unwrap_or(0) >= 3 {
            return Err(mismatch("there are at most four levels").field("parentLot"));
        }
        let own = terms.defects_days * app.config.seconds_per_day;
        if own < number(&above["terms"]["defects"]) {
            return Err(bad(
                "the defects period below cannot be shorter than the one above, or the client's \
                            approval will be refused",
            )
            .field("defectsDays"));
        }
    }
    let mut body = json!({
        "label": label, "ratePct": terms.rate_pct, "firstPct": terms.first_pct,
        "defectsDays": terms.defects_days, "longStop": terms.long_stop,
        "agreementDoc": doc(&terms.agreement_doc, "agreementDoc")?,
    });
    let mut seen = vec![payer.to_string()];
    for (key, value, field) in [
        ("payee", &terms.payee_company_id, "payeeCompanyId"),
        ("certifier", &terms.certifier_company_id, "certifierCompanyId"),
    ] {
        // Somebody who has not accepted yet is named by his invitation.
        if value.starts_with("inv_") {
            let open: bool = app.store.db.lock().query_row(
                "SELECT EXISTS(SELECT 1 FROM invitations WHERE id=?1 AND project=?2 AND state='open')",
                params![value, project.id],
                |r| r.get(0),
            )?;
            if !open {
                return Err(mismatch("that invitation is not open").field(field));
            }
            body[format!("{key}InvitationId")] = json!(value);
            continue;
        }
        if !project.parties.iter().any(|(c, _)| c == value) && *value != project.client_now() {
            return Err(mismatch("that company is not part of this project; invite it first").field(field));
        }
        if seen.contains(value) {
            return Err(mismatch("payer, payee and certifier are three different companies").field(field));
        }
        if project.adjudicators.contains(value) {
            return Err(mismatch("an adjudicator cannot be a party").field(field));
        }
        seen.push(value.clone());
        body[format!("{key}CompanyId")] = json!(value);
    }
    Ok(body)
}

fn payer(app: &Shared, session: &Session, project: &Project, parent: Option<u32>) -> Result<String> {
    let payer =
        project.payer_of(parent).ok_or_else(|| mismatch("there is no contract above").field("parentLot"))?;
    session.prepares(&app.store, &payer).map_err(|_| not_allowed("only the payer prepares this contract"))?;
    Ok(payer)
}

pub async fn create(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(terms): Body<Terms>,
) -> Answer {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let payer = payer(&app, &session, &project, terms.parent_lot)?;
    if project.drafts.len() >= 200 {
        return Err(bad("200 unsent contracts are the most"));
    }
    let body = checked(&app, &project, &payer, &terms)?;
    let draft = keyring::id("ld_")?;
    app.store.db.lock().execute(
        "INSERT INTO lot_drafts (id,project,parent,json,created) VALUES (?1,?2,?3,?4,?5)",
        params![draft, id, terms.parent_lot, body.to_string(), now() as i64],
    )?;
    Ok(Json(json!({"draftId": draft})))
}

fn find<'a>(project: &'a Project, draft: &str) -> Result<&'a Draft> {
    project.drafts.iter().find(|d| d.id == draft).ok_or_else(|| not_found("there is no such draft"))
}

pub async fn update(
    State(app): State<Shared>,
    session: Session,
    Path((id, draft)): Path<(String, String)>,
    Body(terms): Body<Terms>,
) -> Result<StatusCode> {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let parent = find(&project, &draft)?.parent;
    let payer = payer(&app, &session, &project, parent)?;
    let body = checked(&app, &project, &payer, &Terms { parent_lot: parent, ..terms.clone() })?;
    let done = app.store.db.lock().execute(
        "UPDATE lot_drafts SET json=?3, version=version+1 WHERE id=?1 AND (?2 IS NULL OR version=?2)",
        params![draft, terms.version, body.to_string()],
    )?;
    if done == 0 {
        return Err(changed("somebody else changed this in the meantime; look again").field("version"));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(app): State<Shared>,
    session: Session,
    Path((id, draft)): Path<(String, String)>,
) -> Result<StatusCode> {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let parent = find(&project, &draft)?.parent;
    payer(&app, &session, &project, parent)?;
    app.store.db.lock().execute("DELETE FROM lot_drafts WHERE id=?1", [&draft])?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Sent {
    lot: u32,
}

/// What the contract on the chain must say for it to be this draft.
fn differs(project: &Project, draft: &Draft, lot: &Value, payer: &str, spd: u64) -> Option<&'static str> {
    let account =
        |id: Option<&str>| id.and_then(|i| project.companies.get(i)).and_then(|c| c.account.clone());
    let body = &draft.body;
    let text = |v: &Value| v.as_str().map(String::from);
    let terms = &lot["terms"];
    let share = |key: &str| body[key].as_f64().and_then(preview::bps).map(u64::from);
    let deed = body["agreementDoc"].as_str().filter(|d| !d.is_empty()).unwrap_or(NO_DOC);
    let checks = [
        ("parentLot", lot["parent"].as_u64() == draft.parent.map(u64::from)),
        ("payer", text(&lot["payer"]) == account(Some(payer))),
        (
            "payee",
            text(&terms["payee"]) == account(body["payeeCompanyId"].as_str()) && !terms["payee"].is_null(),
        ),
        ("certifier", text(&terms["certifier"]) == account(body["certifierCompanyId"].as_str())),
        ("ratePct", terms["rate_bps"].as_u64() == share("ratePct")),
        ("firstPct", terms["first_bps"].as_u64() == share("firstPct")),
        (
            "defectsDays",
            text(&terms["defects"]) == body["defectsDays"].as_u64().map(|d| (d * spd).to_string()),
        ),
        ("longStop", text(&terms["long_stop"]) == body["longStop"].as_u64().map(|d| d.to_string())),
        ("label", terms["label"] == body["label"]),
        ("agreementDoc", terms["deed"] == json!(deed)),
    ];
    checks.into_iter().find(|(_, same)| !same).map(|(name, _)| name)
}

pub async fn sent(
    State(app): State<Shared>,
    session: Session,
    Path((id, draft)): Path<(String, String)>,
    Body(body): Body<Sent>,
) -> Result<StatusCode> {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let found = find(&project, &draft)?.clone();
    let payer = payer(&app, &session, &project, found.parent)?;
    session.signs(&app.store, &payer)?;
    let site = project.site.clone().ok_or_else(|| mismatch("open the site first"))?;
    let snapshot = follow::refresh(&app.chain, &app.store, &site).await?;
    let lot = snapshot["lots"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["id"].as_u64() == Some(u64::from(body.lot)))
        .ok_or_else(|| mismatch("the site has no contract with that number").field("lot"))?;
    if let Some(what) = differs(&project, &found, lot, &payer, app.config.seconds_per_day) {
        return Err(
            mismatch(format!("the contract on the chain differs from the draft: {what}")).field("lot")
        );
    }
    app.store.db.write(|db| {
        let known: Option<String> = db
            .query_row("SELECT draft FROM lots_meta WHERE site=?1 AND lot=?2", params![site, body.lot], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();
        if known.is_some_and(|k| k != draft) {
            return Err(changed("that contract number belongs to another draft").code("exists"));
        }
        db.execute(
            "INSERT OR REPLACE INTO lots_meta VALUES (?1,?2,?3,?4)",
            params![site, body.lot, found.body["label"].as_str(), draft],
        )?;
        for (role, key) in [("contractor", "payeeCompanyId"), ("certifier", "certifierCompanyId")] {
            if let Some(company) = found.body[key].as_str() {
                db.execute(
                    "INSERT OR IGNORE INTO project_parties VALUES (?1,?2,?3,0)",
                    params![id, company, role],
                )?;
            }
        }
        db.execute("DELETE FROM lot_drafts WHERE id=?1", [&draft])?;
        Ok::<_, ApiError>(())
    })?;
    app.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Objection {
    note: String,
}

/// A contractor who will not accept an offer as it is says what should be different. Nothing on the chain
/// changes: the payer is written to, and withdraws the offer and makes a new one if he agrees.
pub async fn object(
    State(app): State<Shared>,
    session: Session,
    Path((id, lot)): Path<(String, u32)>,
    Body(body): Body<Objection>,
) -> Result<StatusCode> {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let found = project.lot(lot).ok_or_else(|| not_found("there is no such contract"))?;
    if found["status"].as_u64() != Some(0) {
        return Err(mismatch("this contract is not an open offer"));
    }
    let company = |value: &Value| value.as_str().and_then(|a| project.by_account(a));
    let payee = company(&found["terms"]["payee"]).ok_or_else(|| not_found("there is no such contract"))?;
    session.prepares(&app.store, &payee.id).map_err(|_| not_allowed("only the contractor of this offer"))?;
    let payer = company(&found["payer"]).ok_or_else(|| not_found("there is no such contract"))?;
    let note: String = body.note.trim().chars().filter(|c| !c.is_control()).take(500).collect();
    if note.is_empty() {
        return Err(bad("write what should be different").field("note"));
    }
    let at = now();
    let what = format!("objection {id} {lot}");
    if app.store.done_at(&what)?.is_some_and(|last| at < last + 600) {
        return Err(slow_down("that was just sent; wait ten minutes"));
    }
    app.store.db.write(|db| {
        let mut query = db.prepare(
            "SELECT u.email FROM members m JOIN users u ON u.id=m.user
             WHERE m.company=?1 AND m.role!='viewer' AND u.email IS NOT NULL",
        )?;
        let to: Vec<String> = query.query_map([&payer.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let text = format!(
            "{} does not accept contract {lot} on {} as offered. They write: {note}\n{}/projects/{id}",
            payee.name, project.name, app.config.origin
        );
        for address in to {
            mail::queue(db, &address, "objection", "Everybody Paid: a contract offer needs a change", &text, "", at)?;
        }
        Ok::<_, ApiError>(())
    })?;
    app.store.mark_done(&what, at)?;
    app.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}
