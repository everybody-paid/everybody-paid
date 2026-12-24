//! The signed-in person: his data, passkeys, sessions, mail settings, calendar address, export and
//! deletion.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    error::{bad, changed, not_found, text, Answer, ApiError, Body, Result},
    rows,
    session::{self, Session},
    Shared,
};
use crate::{
    mail,
    keyring::{self, b64, unb64},
    sponsor::now,
};

pub async fn me(State(app): State<Shared>, session: Session) -> Answer {
    let db = app.store.db.lock();
    let name: String = db.query_row("SELECT name FROM users WHERE id=?1", [&session.user], |r| r.get(0))?;
    let companies = rows(
        &db,
        "SELECT json_object('id',c.id,'name',c.name,'role',m.role,'account',c.account,'signer',
           json(CASE WHEN EXISTS(SELECT 1 FROM passkeys p WHERE p.user=m.user AND p.company=c.id
             AND p.state='active' AND p.rule_id IS NOT NULL) THEN 'true' ELSE 'false' END))
         FROM members m JOIN companies c ON c.id=m.company WHERE m.user=?1 ORDER BY c.name",
        [&session.user],
    )?;
    let passkeys = rows(
        &db,
        "SELECT json_object('id',id,'label',label,'credentialId',credential_id,'companyId',company,
           'state',state,'ruleId',rule_id,'lastUsed',used)
         FROM passkeys WHERE user=?1 AND state!='removed' ORDER BY created",
        [&session.user],
    )?;
    let sessions = rows(
        &db,
        "SELECT json_object('id',id,'device',device,'lastSeen',seen,
           'current',json(CASE WHEN id=?2 THEN 'true' ELSE 'false' END))
         FROM sessions WHERE user=?1 AND expires>?3 ORDER BY seen DESC",
        params![session.user, session.id, now() as i64],
    )?;
    let waiting = session.weak || session.waiting;
    Ok(Json(json!({
        "user": {"id": session.user, "name": name, "email": session.email},
        "companies": if waiting { Value::Array(vec![]) } else { Value::Array(companies) },
        "passkeys": passkeys, "sessions": sessions, "strength": session.strength,
    })))
}

#[derive(Deserialize)]
pub struct Name {
    name: String,
}

pub async fn rename(
    State(app): State<Shared>,
    session: Session,
    Body(body): Body<Name>,
) -> Result<StatusCode> {
    session.strong()?;
    let name = text(&body.name, "name", 200)?;
    app.store.db.lock().execute("UPDATE users SET name=?2 WHERE id=?1", params![session.user, name])?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPasskey {
    credential_id: String,
    public_key: String,
    label: String,
    company_id: Option<String>,
}

/// The first passkey of a person works at once; every later one waits until the company approves it.
pub async fn add_passkey(State(app): State<Shared>, session: Session, Body(new): Body<NewPasskey>) -> Answer {
    let credential = unb64(&new.credential_id)
        .filter(|c| (8..=1023).contains(&c.len()))
        .ok_or_else(|| bad("that is not a credential id").field("credentialId"))?;
    let public = hex::decode(&new.public_key)
        .ok()
        .filter(|k| p256::ecdsa::VerifyingKey::from_sec1_bytes(k).is_ok() && k.len() == 65)
        .ok_or_else(|| bad("that is not a P-256 public key").field("publicKey"))?;
    let label = text(&new.label, "label", 80)?;
    if let Some(company) = &new.company_id {
        let member: bool = app.store.db.lock().query_row(
            "SELECT EXISTS(SELECT 1 FROM members WHERE company=?1 AND user=?2)",
            params![company, session.user],
            |r| r.get(0),
        )?;
        if !member {
            return Err(not_found("there is no such company"));
        }
    }
    let id = keyring::id("pk_")?;
    let at = now();
    let state = app.store.db.write(|db| {
        let had: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM passkeys WHERE user=?1) AND EXISTS(SELECT 1 FROM members WHERE user=?1)",
            [&session.user],
            |r| r.get(0),
        )?;
        let count: u32 = db.query_row(
            "SELECT COUNT(*) FROM passkeys WHERE user=?1 AND state!='removed'",
            [&session.user],
            |r| r.get(0),
        )?;
        if count >= 10 {
            return Err(bad("ten passkeys are the most; remove one first"));
        }
        let state = if had { "waiting" } else { "active" };
        let added = db.execute(
            "INSERT OR IGNORE INTO passkeys (id, user, company, credential_id, public_key, label, state, created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, session.user, new.company_id, b64(&credential), hex::encode(&public), label, state, at as i64],
        )?;
        if added == 0 {
            return Err(super::error::exists("this passkey is registered already"));
        }
        if state == "waiting" {
            if let Some(company) = &new.company_id {
                let mut query = db.prepare(
                    "SELECT u.email FROM members m JOIN users u ON u.id=m.user
                     WHERE m.company=?1 AND m.role IN ('admin','signer') AND u.deleted IS NULL",
                )?;
                let to: Vec<String> = query.query_map([company], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                let body = format!(
                    "A new device waits for your approval. Only approve it if you know who added it.\n{}/company",
                    app.config.origin
                );
                for address in to {
                    mail::queue(db, &address, "device_waiting", "A new device waits", &body, "", at)?;
                }
            }
        }
        Ok::<_, ApiError>(state)
    })?;
    app.wake.notify_one();
    Ok(Json(json!({"id": id, "state": state})))
}

pub async fn remove_passkey(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    session.strong()?;
    app.store.db.write(|db| {
        let found: Option<(String, Option<u32>)> = db
            .query_row(
                "SELECT state, rule_id FROM passkeys WHERE id=?1 AND user=?2 AND state!='removed'",
                params![id, session.user],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (state, rule) = found.ok_or_else(|| not_found("there is no such passkey"))?;
        if state == "active" && rule.is_some() {
            let others: u32 = db.query_row(
                "SELECT COUNT(*) FROM passkeys WHERE user=?1 AND id!=?2 AND state='active' AND rule_id IS NOT NULL",
                params![session.user, id],
                |r| r.get(0),
            )?;
            if others == 0 {
                return Err(changed("this is your only signing key; add and approve another first").code("last_key"));
            }
        }
        // A key with a rule on the chain stays listed until a signer has removed the rule.
        let sql = if rule.is_some() {
            "UPDATE passkeys SET state='removed' WHERE id=?1"
        } else {
            "DELETE FROM passkeys WHERE id=?1"
        };
        db.execute(sql, [&id])?;
        db.execute("DELETE FROM sessions WHERE passkey=?1", [&id])?;
        Ok::<_, ApiError>(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn end_session(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    if id != session.id {
        session.strong()?;
    }
    let ended = app
        .store
        .db
        .lock()
        .execute("DELETE FROM sessions WHERE id=?1 AND user=?2", params![id, session.user])?;
    if ended == 0 {
        return Err(not_found("there is no such session"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Sign out everywhere.
pub async fn end_all(State(app): State<Shared>, session: Session) -> Result<Response> {
    session.strong()?;
    app.store.db.lock().execute("DELETE FROM sessions WHERE user=?1", [&session.user])?;
    let cookie = session::cookie(&app, "", 0);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

#[derive(Deserialize, serde::Serialize)]
pub struct Notifications {
    reminders: bool,
    activity: bool,
}

pub async fn notifications(State(app): State<Shared>, session: Session) -> Result<Json<Notifications>> {
    session.strong()?;
    let found = app
        .store
        .db
        .lock()
        .query_row("SELECT reminders, activity FROM preferences WHERE user=?1", [&session.user], |r| {
            Ok(Notifications { reminders: r.get(0)?, activity: r.get(1)? })
        })
        .optional()?;
    Ok(Json(found.unwrap_or(Notifications { reminders: true, activity: true })))
}

pub async fn set_notifications(
    State(app): State<Shared>,
    session: Session,
    Body(new): Body<Notifications>,
) -> Result<StatusCode> {
    session.strong()?;
    app.store.db.lock().execute(
        "INSERT OR REPLACE INTO preferences VALUES (?1,?2,?3)",
        params![session.user, new.reminders, new.activity],
    )?;
    Ok(StatusCode::NO_CONTENT)
}

/// A new feed address; the one before stops working.
pub async fn calendar_address(State(app): State<Shared>, session: Session) -> Answer {
    session.strong()?;
    let token = keyring::token()?;
    app.store.db.lock().execute(
        "INSERT OR REPLACE INTO calendar_tokens VALUES (?1,?2)",
        params![session.user, keyring::sha(token.as_bytes())],
    )?;
    Ok(Json(json!({"url": format!("{}/v1/calendar/{token}.ics", app.config.origin)})))
}

pub async fn export(State(app): State<Shared>, session: Session) -> Result<Response> {
    session.strong()?;
    let db = app.store.db.lock();
    let one = |sql: &str| rows(&db, sql, [&session.user]);
    let body = json!({
        "user": one("SELECT json_object('id',id,'email',email,'name',name,'created',created) FROM users WHERE id=?1")?,
        "companies": one("SELECT json_object('company',c.id,'name',c.name,'role',m.role) FROM members m
            JOIN companies c ON c.id=m.company WHERE m.user=?1")?,
        "passkeys": one("SELECT json_object('label',label,'publicKey',public_key,'state',state,'created',created,
            'lastUsed',used) FROM passkeys WHERE user=?1")?,
        "sessions": one("SELECT json_object('device',device,'created',created,'lastSeen',seen)
            FROM sessions WHERE user=?1")?,
        "notifications": one("SELECT json_object('reminders',reminders,'activity',activity)
            FROM preferences WHERE user=?1")?,
        "invitationsSent": one("SELECT json_object('kind',kind,'email',email,'created',created,'state',state)
            FROM invitations WHERE by=?1")?,
        "calls": one("SELECT json_object('hash',hash,'function',fn,'at',at,'state',state)
            FROM submissions WHERE user=?1")?,
        "pushDevices": one("SELECT json_object('endpoint',endpoint,'created',created) FROM push WHERE user=?1")?,
    });
    let headers = [(header::CONTENT_DISPOSITION, "attachment; filename=\"everybody-paid-my-data.json\"")];
    Ok((headers, Json(body)).into_response())
}

/// Name and address are removed, keys and sessions deleted. What is on the chain stays there.
pub async fn delete(State(app): State<Shared>, session: Session) -> Result<Response> {
    session.strong()?;
    let at = now() as i64;
    app.store.db.write(|db| {
        let stuck: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM members m WHERE m.user=?1 AND m.role='admin'
               AND NOT EXISTS(SELECT 1 FROM members a WHERE a.company=m.company AND a.role='admin' AND a.user!=?1)
               AND (EXISTS(SELECT 1 FROM members o WHERE o.company=m.company AND o.user!=?1)
                 OR EXISTS(SELECT 1 FROM project_parties p WHERE p.company=m.company)))",
            [&session.user],
            |r| r.get(0),
        )?;
        if stuck {
            return Err(changed("you are the only admin of a company that is still in use").code("last_admin"));
        }
        let address = &session.email;
        for sql in [
            "DELETE FROM codes WHERE email=?1",
            "DELETE FROM invitations WHERE email=?1",
            "DELETE FROM outbox WHERE \"to\"=?1",
            "DELETE FROM suppressions WHERE email=?1",
            "DELETE FROM events WHERE key LIKE 'bounce:' || ?1 || ':%'",
        ] {
            db.execute(sql, [address])?;
        }
        for sql in [
            "DELETE FROM sessions WHERE user=?1",
            "DELETE FROM preferences WHERE user=?1",
            "DELETE FROM calendar_tokens WHERE user=?1",
            "DELETE FROM push WHERE user=?1",
            "DELETE FROM events_sent WHERE user=?1",
            "DELETE FROM passkeys WHERE user=?1 AND rule_id IS NULL",
            "UPDATE passkeys SET state='removed', label='' WHERE user=?1",
            "DELETE FROM members WHERE user=?1",
        ] {
            db.execute(sql, [&session.user])?;
        }
        db.execute("UPDATE users SET email=NULL, name='', deleted=?2 WHERE id=?1", params![session.user, at])?;
        Ok::<_, ApiError>(())
    })?;
    // Delete leaves copies in the write-ahead log until it is folded back.
    let _ = app.store.db.lock().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    let cookie = session::cookie(&app, "", 0);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}
