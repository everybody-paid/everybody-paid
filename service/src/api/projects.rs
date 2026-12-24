//! Projects: a draft until the client opens its site on the chain. From then on its terms are the chain's.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    error::{bad, changed, mismatch, not_allowed, not_found, text, Answer, ApiError, Body, Result},
    session::Session,
    Shared,
};
use crate::{
    config::USDC,
    follow, preview, keyring,
    sponsor::now,
    views::{self, Project},
};

pub const NO_DOC: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct As {
    pub company_id: Option<String>,
}

/// The user's companies.
pub fn companies_of(app: &Shared, session: &Session) -> Result<Vec<String>> {
    session.strong()?;
    let db = app.store.db.lock();
    let mut query = db.prepare("SELECT company FROM members WHERE user=?1 ORDER BY company")?;
    let ids = query.query_map([&session.user], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// The project and the company the user sees it as. A project one has no part in does not exist.
pub fn open(app: &Shared, session: &Session, id: &str, wanted: Option<&str>) -> Result<(Project, String)> {
    let missing = || not_found("there is no such project");
    let mine = companies_of(app, session)?;
    let project = views::load(&app.store, id)?.ok_or_else(missing)?;
    let company = mine
        .into_iter()
        .filter(|c| wanted.is_none_or(|w| w == c))
        .find(|c| !project.roles(c).is_empty())
        .ok_or_else(missing)?;
    Ok((project, company))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct New {
    company_id: String,
    name: String,
}

pub async fn create(State(app): State<Shared>, session: Session, Body(new): Body<New>) -> Answer {
    session.prepares(&app.store, &new.company_id)?;
    let name = text(&new.name, "name", 200)?;
    let id = keyring::id("pj_")?;
    app.store.db.write(|db| {
        let have: u32 =
            db.query_row("SELECT COUNT(*) FROM projects WHERE client=?1", [&new.company_id], |r| r.get(0))?;
        if have >= 500 {
            return Err(bad("500 projects per company are the most"));
        }
        db.execute(
            "INSERT INTO projects (id,client,name,periods,min_own,created) VALUES (?1,?2,?3,?4,2000,?5)",
            params![
                id,
                new.company_id,
                name,
                serde_json::to_string(&preview::Periods::default())?,
                now() as i64
            ],
        )?;
        db.execute("INSERT INTO project_parties VALUES (?1,?2,'client',0)", params![id, new.company_id])?;
        Ok::<_, ApiError>(())
    })?;
    Ok(Json(json!({"id": id, "version": 1})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    version: u32,
    name: Option<String>,
    site_address: Option<String>,
    adjudicators: Option<Vec<String>>,
    periods: Option<preview::Periods>,
    min_own_pct: Option<f64>,
    agreement_doc: Option<String>,
}

/// 64 hex digits, or nothing.
pub fn doc(value: &str, field: &'static str) -> Result<String> {
    let value = value.trim().to_lowercase();
    let hex = value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit());
    if value.is_empty() || hex {
        Ok(value)
    } else {
        Err(bad("a document is named by its 64 digit hash").field(field))
    }
}

pub async fn update(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(patch): Body<Patch>,
) -> Result<StatusCode> {
    let (project, _) = open(&app, &session, &id, None)?;
    session
        .prepares(&app.store, &project.client)
        .map_err(|_| not_allowed("only the client changes a project"))?;
    if project.site.is_some() {
        return Err(changed("the site is open; its terms are fixed on the chain").code("opened"));
    }
    let name = patch.name.as_deref().map(|n| text(n, "name", 200)).transpose()?;
    let address = patch
        .site_address
        .as_deref()
        .map(|a| if a.trim().is_empty() { Ok(String::new()) } else { text(a, "siteAddress", 300) })
        .transpose()?;
    if patch.periods.is_some_and(|p| !p.fit()) {
        return Err(bad("every period is between 1 and 90 days").field("periods"));
    }
    let min_own = patch
        .min_own_pct
        .map(|p| preview::bps(p).ok_or_else(|| bad("a share is 0 to 100 percent").field("minOwnPct")))
        .transpose()?;
    let agreement = patch.agreement_doc.as_deref().map(|d| doc(d, "agreementDoc")).transpose()?;
    if let Some(list) = &patch.adjudicators {
        let unique: std::collections::BTreeSet<_> = list.iter().collect();
        if list.len() > 3
            || unique.len() != list.len()
            || !list.iter().all(|c| project.adjudicators.contains(c))
        {
            return Err(bad("choose one to three adjudicators who have accepted").field("adjudicators"));
        }
    }
    app.store.db.write(|db| {
        let done = db.execute(
            "UPDATE projects SET name=COALESCE(?3,name), site_address=COALESCE(?4,site_address),
             periods=COALESCE(?5,periods), min_own=COALESCE(?6,min_own), agreement_doc=COALESCE(?7,agreement_doc),
             version=version+1 WHERE id=?1 AND version=?2 AND site IS NULL",
            params![
                id,
                patch.version,
                name,
                address,
                patch.periods.map(|p| serde_json::to_string(&p)).transpose()?,
                min_own,
                agreement
            ],
        )?;
        if done == 0 {
            return Err(changed("somebody else changed this in the meantime; look again").field("version"));
        }
        if let Some(list) = &patch.adjudicators {
            db.execute("DELETE FROM project_parties WHERE project=?1 AND role='adjudicator'", [&id])?;
            for (position, company) in list.iter().enumerate() {
                db.execute(
                    "INSERT INTO project_parties VALUES (?1,?2,'adjudicator',?3)",
                    params![id, company, position as u32],
                )?;
            }
        }
        Ok::<_, ApiError>(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list(State(app): State<Shared>, session: Session, Query(query): Query<super::Page>) -> Answer {
    let mut ids = std::collections::BTreeMap::new();
    for company in companies_of(&app, &session)? {
        for id in views::projects_of(&app.store, &company)? {
            ids.entry(id).or_insert_with(|| company.clone());
        }
    }
    let (ids, next) = query.cut(ids.into_iter(), |(id, _)| id);
    let mut items = Vec::new();
    for (id, company) in ids {
        if let Some(project) = views::load(&app.store, &id)? {
            items.push(project.view(&company));
        }
    }
    Ok(Json(json!({"items": items, "next": next})))
}

pub async fn one(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Query(query): Query<As>,
) -> Answer {
    let (mut project, company) = open(&app, &session, &id, query.company_id.as_deref())?;
    // A view older than a few seconds is read again; with no network the last one is shown with its time.
    if let Some(site) = project.site.clone() {
        if now().saturating_sub(project.read_at) > 5 {
            match follow::refresh_soon(&app.chain, &app.store, &site).await {
                Ok(_) => project = views::load(&app.store, &id)?.unwrap_or(project),
                Err(error) => crate::log::problem("refresh", &format!("{error:#}")),
            }
        }
    }
    Ok(Json(project.view(&company)))
}

#[derive(Deserialize)]
pub struct Opened {
    site: String,
}

/// What the chain must say for this draft to be the site that was opened.
fn differs(project: &Project, terms: &Value, client: &Value, seconds_per_day: u64) -> Option<&'static str> {
    let account = |id: &str| project.companies.get(id).and_then(|c| c.account.clone());
    let text = |v: &Value| v.as_str().map(String::from);
    if text(client) != account(&project.client) {
        return Some("client");
    }
    let judges: Vec<Option<String>> = project.adjudicators.iter().map(|c| account(c)).collect();
    let chain: Vec<Option<String>> =
        terms["adjudicators"].as_array().into_iter().flatten().map(text).collect();
    if judges != chain || judges.is_empty() {
        return Some("adjudicators");
    }
    let p = project.periods;
    for (name, days) in
        [("certify", p.certify), ("answer", p.answer), ("decide", p.decide), ("object", p.object)]
    {
        if text(&terms["periods"][name]) != Some((days * seconds_per_day).to_string()) {
            return Some("periods");
        }
    }
    if terms["min_own_bps"].as_u64() != Some(u64::from(project.min_own)) {
        return Some("minOwnPct");
    }
    if terms["title"].as_str() != Some(views::title(&project.name).as_str()) {
        return Some("name");
    }
    if terms["token"] != json!(USDC) || !terms["vault"].is_null() {
        return Some("token");
    }
    let deed = if project.agreement_doc.is_empty() { NO_DOC } else { &project.agreement_doc };
    (terms["deed"] != json!(deed)).then_some("agreementDoc")
}

pub async fn opened(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(body): Body<Opened>,
) -> Result<StatusCode> {
    let (project, _) = open(&app, &session, &id, None)?;
    session.signs(&app.store, &project.client)?;
    if project.site.is_some() {
        return if project.site.as_deref() == Some(body.site.as_str()) {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(changed("this project has another site already").code("opened"))
        };
    }
    if !body.site.starts_with('C') || !app.chain.is_site(&app.config.factory, &body.site).await? {
        return Err(mismatch("that is not a site of Everybody Paid").field("site"));
    }
    let snapshot = app.chain.snapshot(&body.site).await?;
    if let Some(what) = differs(&project, &snapshot["terms"], &snapshot["client"], app.config.seconds_per_day)
    {
        let message = format!("the site on the chain has other terms than this draft: {what}");
        return Err(mismatch(message).field("site"));
    }
    let taken: Option<String> = app
        .store
        .db
        .lock()
        .query_row("SELECT id FROM projects WHERE site=?1", [&body.site], |r| r.get(0))
        .optional()?;
    if taken.is_some() {
        return Err(changed("that site belongs to another project").code("exists"));
    }
    app.store.commit(std::slice::from_ref(&body.site), &[], None)?;
    app.store.db.lock().execute(
        "UPDATE projects SET site=?2, version=version+1 WHERE id=?1 AND site IS NULL",
        params![id, body.site],
    )?;
    follow::refresh(&app.chain, &app.store, &body.site).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    periods: preview::Periods,
    adjudicators: u64,
    lot: AskLot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskLot {
    defects_days: u64,
    long_stop: u64,
    rate_pct: f64,
    first_pct: f64,
}

pub async fn preview_route(State(app): State<Shared>, _session: Session, Body(ask): Body<Ask>) -> Answer {
    if !ask.periods.fit() {
        return Err(bad("every period is between 1 and 90 days").field("periods"));
    }
    if !(1..=3).contains(&ask.adjudicators) {
        return Err(bad("one to three adjudicators").field("adjudicators"));
    }
    let share =
        |p: f64, field| preview::bps(p).ok_or_else(|| bad("a percentage with two decimals").field(field));
    let lot = preview::Lot {
        defects_days: ask.lot.defects_days,
        long_stop: ask.lot.long_stop,
        rate_bps: share(ask.lot.rate_pct, "ratePct")?,
        first_bps: share(ask.lot.first_pct, "firstPct")?,
    };
    let day = app.config.seconds_per_day;
    if lot.defects_days > preview::MAX_DEFECTS_DAYS {
        return Err(bad("the defects period is at most five years").field("defectsDays"));
    }
    let out = preview::of(&ask.periods, ask.adjudicators, &lot, now(), day);
    Ok(Json(serde_json::to_value(out)?))
}
