//! Invitations: a link and a mail, bound to the address they were sent to, good once, for 14 days.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    error::{
        bad, expired, mismatch, not_allowed, not_found, revoked, slow_down, used, Answer, ApiError, Body,
        Result,
    },
    session::Session,
    Shared,
};
use crate::{mail, keyring, sponsor::now};

const LIFE: u64 = 14 * 86_400;
const RESENDS_A_DAY: u32 = 3;
const OPEN_PER_COMPANY: u32 = 100;

pub struct New {
    pub kind: &'static str,
    pub email: String,
    pub company: String,
    pub project: Option<String>,
    pub role: &'static str,
    pub draft: Option<String>,
    pub message: String,
}

fn send(
    app: &Shared,
    db: &rusqlite::Connection,
    to: &str,
    from: &str,
    role: &str,
    message: &str,
    token: &str,
) -> Result<String> {
    let url = format!("{}/join/{token}", app.config.origin);
    let note = if message.is_empty() { String::new() } else { format!("\nThey write: {message}\n") };
    let body = format!(
        "{from} invites you to Everybody Paid as {role}.\n{note}\nOpen within 14 days, signed in with this address:\n{url}\n\n\
         Everybody Paid is how a building site gets paid: the client pays once and every company gets its \
         money in the same second. It runs on the Stellar test network: test money, no legal effect. If you \
         do not know the sender, ignore this mail."
    );
    mail::queue(db, to, "invited", &format!("Everybody Paid: invitation from {from}"), &body, "", now())?;
    Ok(url)
}

fn company_name(db: &rusqlite::Connection, id: &str) -> rusqlite::Result<String> {
    db.query_row("SELECT name FROM companies WHERE id=?1", [id], |r| r.get(0))
}

pub fn create(app: &Shared, session: &Session, new: &New) -> Answer {
    let id = keyring::id("inv_")?;
    let token = keyring::token()?;
    let at = now();
    let url = app.store.db.write(|db| {
        let open: u32 = db.query_row(
            "SELECT COUNT(*) FROM invitations WHERE company=?1 AND state='open' AND expires>?2",
            params![new.company, at as i64],
            |r| r.get(0),
        )?;
        let today: u32 = db.query_row(
            "SELECT COUNT(*) FROM invitations WHERE by=?1 AND created>?2",
            params![session.user, at as i64 - 86_400],
            |r| r.get(0),
        )?;
        if open >= OPEN_PER_COMPANY || today >= 50 {
            return Err(slow_down("too many invitations; withdraw some or wait until tomorrow"));
        }
        db.execute(
            "INSERT INTO invitations (id,token_hash,kind,email,company,project,role,draft,message,state,by,
             created,expires) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'open',?10,?11,?12)",
            params![
                id,
                keyring::sha(token.as_bytes()),
                new.kind,
                new.email,
                new.company,
                new.project,
                new.role,
                new.draft,
                new.message,
                session.user,
                at as i64,
                (at + LIFE) as i64
            ],
        )?;
        let from = company_name(db, &new.company)?;
        send(app, db, &new.email, &from, new.role, &new.message, &token)
    })?;
    app.wake.notify_one();
    Ok(Json(json!({"id": id, "url": url})))
}

struct Found {
    id: String,
    kind: String,
    email: String,
    company: String,
    project: Option<String>,
    role: String,
    draft: Option<String>,
    state: String,
    expires: u64,
}

fn find(db: &rusqlite::Connection, token: &str) -> Result<Found> {
    db.query_row(
        "SELECT id,kind,email,company,project,role,draft,state,expires FROM invitations WHERE token_hash=?1",
        [keyring::sha(token.as_bytes())],
        |r| {
            Ok(Found {
                id: r.get(0)?,
                kind: r.get(1)?,
                email: r.get(2)?,
                company: r.get(3)?,
                project: r.get(4)?,
                role: r.get(5)?,
                draft: r.get(6)?,
                state: r.get(7)?,
                expires: r.get::<_, i64>(8)? as u64,
            })
        },
    )
    .optional()?
    .ok_or_else(|| not_found("there is no such invitation"))
}

fn usable(found: &Found) -> Result<()> {
    match found.state.as_str() {
        "open" if found.expires > now() => Ok(()),
        "open" => Err(expired("this invitation has run out; ask for a new one")),
        "accepted" => Err(used("this invitation has been used")),
        _ => Err(revoked("this invitation was withdrawn or declined")),
    }
}

/// `a***@b.com`
pub fn hint(address: &str) -> String {
    let (local, domain) = address.split_once('@').unwrap_or((address, ""));
    format!("{}***@{domain}", local.chars().next().unwrap_or('*'))
}

pub async fn show(State(app): State<Shared>, Path(token): Path<String>) -> Answer {
    let db = app.store.db.lock();
    let found = find(&db, &token)?;
    let project: Option<String> = match &found.project {
        Some(id) => db.query_row("SELECT name FROM projects WHERE id=?1", [id], |r| r.get(0)).optional()?,
        None => None,
    };
    let state = match usable(&found) {
        Ok(()) => "open",
        Err(e) => e.code,
    };
    Ok(Json(json!({
        "kind": found.kind, "project": project, "from": company_name(&db, &found.company)?,
        "role": found.role, "emailHint": hint(&found.email), "expiresAt": found.expires, "state": state,
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accept {
    company_id: Option<String>,
}

pub async fn accept(
    State(app): State<Shared>,
    session: Session,
    Path(token): Path<String>,
    Body(body): Body<Accept>,
) -> Answer {
    session.strong()?;
    let found = find(&app.store.db.lock(), &token)?;
    usable(&found)?;
    if found.email != session.email {
        return Err(not_allowed("this invitation was sent to another address; sign in with that one")
            .code("wrong_email"));
    }
    // A role on a project is taken by a company of the person, one that can sign.
    let company = if found.kind == "member" {
        None
    } else {
        let company = body.company_id.ok_or_else(|| bad("choose the company").field("companyId"))?;
        session.prepares(&app.store, &company)?;
        Some(company)
    };
    app.store.db.write(|db| {
        // Taken first: of two clicks only one gets a row.
        let taken = db.execute(
            "UPDATE invitations SET state='accepted', accepted_company=?2 WHERE id=?1 AND state='open'",
            params![found.id, company],
        )?;
        if taken == 0 {
            return Err(used("this invitation has been used"));
        }
        match (&company, &found.project) {
            (None, _) => {
                db.execute(
                    "INSERT OR IGNORE INTO members VALUES (?1,?2,?3)",
                    params![found.company, session.user, found.role],
                )?;
            }
            (Some(company), Some(project)) => {
                let account: Option<String> =
                    db.query_row("SELECT account FROM companies WHERE id=?1", [company], |r| r.get(0))?;
                if account.is_none() {
                    return Err(mismatch("your company needs its account first").field("companyId"));
                }
                if *company == found.company {
                    return Err(mismatch("a company cannot invite itself").field("companyId"));
                }
                take_role(db, project, company, &found.role)?;
                // Also the contracts that were saved after the invitation went out and only name it.
                for draft in drafts_naming(db, project, &found.id, found.draft.as_deref())? {
                    fill_draft(db, &draft, &found.role, &found.id, company)?;
                }
            }
            _ => return Err(not_found("there is no such invitation")),
        }
        let inviter: Option<String> = db
            .query_row(
                "SELECT u.email FROM invitations i JOIN users u ON u.id=i.by WHERE i.id=?1",
                [&found.id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        if let Some(to) = inviter {
            let name = company_name(db, company.as_deref().unwrap_or(&found.company))?;
            let of: Option<String> = match &found.project {
                Some(id) => db
                    .query_row("SELECT name FROM projects WHERE id=?1", [id], |r| r.get(0))
                    .optional()?,
                None => None,
            };
            let of = of.map(|p| format!(" on {p}")).unwrap_or_default();
            let text = format!(
                "{name} accepted your invitation as {}{of}. What is next waits for you here:\n{}/",
                found.role, app.config.origin
            );
            mail::queue(
                db,
                &to,
                "invitation_accepted",
                "Everybody Paid: invitation accepted",
                &text,
                "",
                now(),
            )?;
        }
        Ok::<_, ApiError>(())
    })?;
    app.wake.notify_one();
    Ok(Json(json!({"projectId": found.project, "companyId": company.unwrap_or(found.company)})))
}

/// The roles of one project exclude each other where the contract excludes them.
fn take_role(db: &rusqlite::Connection, project: &str, company: &str, role: &str) -> Result<()> {
    let mut query = db.prepare("SELECT role FROM project_parties WHERE project=?1 AND company=?2")?;
    let have: Vec<String> =
        query.query_map([project, company], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let clash = have.iter().any(|h| (h == "adjudicator") != (role == "adjudicator"));
    if clash {
        return Err(mismatch("an adjudicator cannot also be a party of the project"));
    }
    let position: u32 = db.query_row(
        "SELECT COUNT(*) FROM project_parties WHERE project=?1 AND role=?2",
        [project, role],
        |r| r.get(0),
    )?;
    if role == "adjudicator" && position >= 3 && !have.iter().any(|h| h == role) {
        return Err(mismatch("a project has at most three adjudicators"));
    }
    db.execute(
        "INSERT OR IGNORE INTO project_parties VALUES (?1,?2,?3,?4)",
        params![project, company, role, position],
    )?;
    Ok(())
}

fn drafts_naming(
    db: &rusqlite::Connection,
    project: &str,
    invitation: &str,
    own: Option<&str>,
) -> Result<Vec<String>> {
    let mut query = db.prepare(
        "SELECT id FROM lot_drafts WHERE project=?1 AND (id=?3
         OR json_extract(json,'$.payeeInvitationId')=?2 OR json_extract(json,'$.certifierInvitationId')=?2)",
    )?;
    let ids = query.query_map(params![project, invitation, own], |r| r.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

/// A contract prepared for somebody who was not here yet gets his company now.
fn fill_draft(
    db: &rusqlite::Connection,
    draft: &str,
    role: &str,
    invitation: &str,
    company: &str,
) -> Result<()> {
    let key = match role {
        "contractor" => "payee",
        "certifier" => "certifier",
        _ => return Ok(()),
    };
    let json: Option<String> =
        db.query_row("SELECT json FROM lot_drafts WHERE id=?1", [draft], |r| r.get(0)).optional()?;
    let Some(json) = json else { return Ok(()) };
    let mut value: Value = serde_json::from_str(&json)?;
    let waiting = format!("{key}InvitationId");
    if value[&waiting] == json!(invitation) || value[format!("{key}CompanyId")].is_null() {
        value[format!("{key}CompanyId")] = json!(company);
        value[&waiting] = Value::Null;
        db.execute(
            "UPDATE lot_drafts SET json=?2, version=version+1 WHERE id=?1",
            params![draft, value.to_string()],
        )?;
    }
    Ok(())
}

pub async fn decline(
    State(app): State<Shared>,
    session: Session,
    Path(token): Path<String>,
) -> Result<StatusCode> {
    session.strong()?;
    let db = app.store.db.lock();
    let found = find(&db, &token)?;
    usable(&found)?;
    if found.email != session.email {
        return Err(not_allowed("this invitation was sent to another address").code("wrong_email"));
    }
    db.execute("UPDATE invitations SET state='declined' WHERE id=?1 AND state='open'", [&found.id])?;
    Ok(StatusCode::NO_CONTENT)
}

/// The sender's company of an invitation the user may manage.
fn own(app: &Shared, session: &Session, id: &str) -> Result<String> {
    let company: Option<String> = app
        .store
        .db
        .lock()
        .query_row("SELECT company FROM invitations WHERE id=?1", [id], |r| r.get(0))
        .optional()?;
    let missing = || not_found("there is no such invitation");
    let company = company.ok_or_else(missing)?;
    session.prepares(&app.store, &company).map_err(|_| missing())?;
    Ok(company)
}

pub async fn withdraw(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    own(&app, &session, &id)?;
    let done = app
        .store
        .db
        .lock()
        .execute("UPDATE invitations SET state='revoked' WHERE id=?1 AND state='open'", [&id])?;
    if done == 0 {
        return Err(used("this invitation is not open any more"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A new link, the old one stops.
pub async fn resend(State(app): State<Shared>, session: Session, Path(id): Path<String>) -> Answer {
    let company = own(&app, &session, &id)?;
    let token = keyring::token()?;
    let at = now();
    let url = app.store.db.write(|db| {
        let (email, role, message, state, day, count): (String, String, String, String, u64, u32) = db
            .query_row(
                "SELECT email,role,message,state,resent_day,resends FROM invitations WHERE id=?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? as u64, r.get(5)?)),
            )?;
        if state != "open" {
            return Err(used("this invitation is not open any more"));
        }
        let count = if day == at / 86_400 { count } else { 0 };
        if count >= RESENDS_A_DAY {
            return Err(slow_down("three times a day is the most"));
        }
        db.execute(
            "UPDATE invitations SET token_hash=?2, expires=?3, resent_day=?4, resends=?5 WHERE id=?1",
            params![id, keyring::sha(token.as_bytes()), (at + LIFE) as i64, (at / 86_400) as i64, count + 1],
        )?;
        let from = company_name(db, &company)?;
        send(&app, db, &email, &from, &role, &message, &token)
    })?;
    app.wake.notify_one();
    Ok(Json(json!({"id": id, "url": url})))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_hint_shows_one_letter() {
        assert_eq!(super::hint("anna.k@beton.example"), "a***@beton.example");
        assert_eq!(super::hint("ü@x.de"), "ü***@x.de");
    }
}
