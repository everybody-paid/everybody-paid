//! The inbox of a company: duties from the chain, and what waits in the service itself.

use std::collections::BTreeSet;

use axum::{
    extract::{Query, State},
    Json,
};
use rusqlite::params;
use serde_json::{json, Value};

use super::{
    error::Answer,
    projects, rows,
    session::{Role, Session},
    Shared,
};
use crate::{
    follow,
    inbox::{self, item, Item},
    sponsor::now,
    views,
};

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}

/// Items that live in the store: invitations, devices, keys, mail.
fn own(app: &Shared, session: &Session, company: &str, role: Role) -> super::error::Result<Vec<Item>> {
    let db = app.store.db.lock();
    let at = now() as i64;
    let mut items = Vec::new();
    for row in rows(
        &db,
        "SELECT json_object('id',id,'project',project,'expires',expires,'created',created) FROM invitations
         WHERE email=?1 AND state='open' AND expires>?2",
        params![session.email, at],
    )? {
        let mut i = item("invitation", text(&row, "id").into(), &["accept", "decline"]);
        i.project_id = row["project"].as_str().map(String::from);
        i.deadline = row["expires"].as_u64();
        i.at = row["created"].as_u64().unwrap_or(0);
        i.can_sign = true;
        items.push(i);
    }
    for row in rows(
        &db,
        "SELECT json_object('id',i.id,'project',i.project,'created',i.created) FROM invitations i
         JOIN suppressions s ON s.email=i.email WHERE i.company=?1 AND i.state='open' AND i.expires>?2",
        params![company, at],
    )? {
        let mut i = item("mail_bounced", format!("bounce:{}", text(&row, "id")), &["revoke"]);
        i.project_id = row["project"].as_str().map(String::from);
        i.at = row["created"].as_u64().unwrap_or(0);
        items.push(i);
    }
    if matches!(role, Role::Admin | Role::Signer) {
        for row in rows(
            &db,
            "SELECT json_object('id',p.id,'created',p.created,'role',m.role,'state',p.state,'rule',p.rule_id)
             FROM passkeys p LEFT JOIN members m ON m.company=p.company AND m.user=p.user
             WHERE p.company=?1 AND (p.state='waiting' OR (p.rule_id IS NOT NULL
               AND (p.state='removed' OR m.role IN ('preparer','viewer'))))",
            [company],
        )? {
            let demoted = !row["rule"].is_null()
                && matches!(row["role"].as_str(), Some("preparer" | "viewer"));
            let removed = row["state"] == json!("removed") || demoted;
            let (kind, action): (_, &[&str]) = if removed {
                ("remove_signer", &["remove_context_rule"])
            } else {
                ("approve_device", &["add_context_rule"])
            };
            let mut i = item(kind, format!("{kind}:{}", text(&row, "id")), action);
            i.at = row["created"].as_u64().unwrap_or(0);
            items.push(i);
        }
        let keys: u32 = db.query_row(
            "SELECT COUNT(*) FROM passkeys WHERE company=?1 AND state='active' AND rule_id IS NOT NULL",
            [company],
            |r| r.get(0),
        )?;
        if keys == 1 {
            let mut i = item("add_second_key", format!("second:{company}"), &["add_context_rule"]);
            i.if_nothing = inbox::IfNothing { code: "key_lost", amount: None, who_gets: None };
            items.push(i);
        }
    }
    Ok(items)
}

pub async fn get(State(app): State<Shared>, session: Session, Query(query): Query<projects::As>) -> Answer {
    let companies = projects::companies_of(&app, &session)?;
    let wanted: Vec<String> =
        companies.into_iter().filter(|c| query.company_id.as_ref().is_none_or(|w| w == c)).collect();
    if wanted.is_empty() && query.company_id.is_some() {
        return Err(super::error::not_found("there is no such company"));
    }
    let at = now();
    let mut items = Vec::new();
    let mut read = BTreeSet::new();
    for company in &wanted {
        let role = session.role(&app.store, company)?;
        let signs = session.signs(&app.store, company).is_ok();
        items.extend(own(&app, &session, company, role)?);
        for id in views::projects_of(&app.store, company)? {
            let Some(mut project) = views::load(&app.store, &id)? else { continue };
            // A view that may be a minute old is read again, a few per request.
            if let Some(site) = project.site.clone() {
                if at.saturating_sub(project.read_at) > 60
                    && read.len() < 5
                    && read.insert(site.clone())
                    && follow::refresh_soon(&app.chain, &app.store, &site).await.is_ok()
                {
                    project = views::load(&app.store, &id)?.unwrap_or(project);
                }
            }
            items.extend(inbox::of(&project, company, at, app.config.seconds_per_day).into_iter().map(
                |mut i| {
                    i.can_sign = signs;
                    i
                },
            ));
        }
        if signs {
            for i in &mut items {
                i.can_sign |= matches!(i.kind, "approve_device" | "remove_signer" | "add_second_key");
            }
        }
    }
    let mut seen = BTreeSet::new();
    items.retain(|i| seen.insert(i.key.clone()));
    inbox::sort(&mut items);
    Ok(Json(json!({"items": items, "next": null})))
}
