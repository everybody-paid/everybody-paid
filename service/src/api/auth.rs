//! Signing in: a six digit code by mail, or a passkey. Answers never say whether an address is known.

use axum::{
    extract::{Extension, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{
    error::{bad, email, sign_in, Body, Result},
    guard::Origin,
    session::{self, Session},
    Shared,
};
use crate::{
    mail, passkey,
    keyring::{self, b64, unb64},
    sponsor::now,
};

const CODE_LIFE: u64 = 600;
/// Wrong codes one place may try for one address in an hour, and all places together.
const TRIES_AN_HOUR: u32 = 5;
const TRIES_AN_HOUR_ALL: u32 = 100;
/// Codes one place may ask for one address in an hour, and all places together.
const CODES_AN_HOUR: u32 = 5;
const CODES_AN_HOUR_ALL: u32 = 25;
/// Addresses nobody here knows that may be written to in an hour, all places together.
const STRANGERS_AN_HOUR: u32 = 60;

#[derive(Deserialize)]
pub struct Ask {
    email: String,
}

fn six_digits() -> Result<String> {
    // Drop the top of the range so that every code is equally likely.
    loop {
        let n = u32::from_le_bytes(keyring::random::<4>()?);
        if n < u32::MAX - u32::MAX % 1_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

fn code_hash(address: &str, code: &str) -> String {
    keyring::sha(format!("{address}:{code}").as_bytes())
}

pub async fn code(
    State(app): State<Shared>,
    Extension(Origin(from)): Extension<Origin>,
    Body(ask): Body<Ask>,
) -> Result<StatusCode> {
    let address = email(&ask.email)?;
    let code = six_digits()?;
    let at = now();
    let from = from.to_string();
    app.store.db.write(|db| {
        let hour = (at / 3600) as i64;
        let count = |sql: &str, of: &[&dyn rusqlite::ToSql]| db.query_row(sql, of, |r| r.get::<_, u32>(0));
        let here = count(
            "SELECT COALESCE(SUM(sent_in_hour),0) FROM codes WHERE email=?1 AND origin=?2 AND hour=?3",
            &[&address, &from, &hour],
        )?;
        let all = count(
            "SELECT COALESCE(SUM(sent_in_hour),0) FROM codes WHERE email=?1 AND hour=?2",
            &[&address, &hour],
        )?;
        let known = count("SELECT COUNT(*) FROM users WHERE email=?1", &[&address])? > 0;
        let strangers = count(
            "SELECT COUNT(DISTINCT email) FROM codes WHERE hour=?1 AND email NOT IN
             (SELECT email FROM users WHERE email IS NOT NULL)",
            &[&hour],
        )?;
        if here >= CODES_AN_HOUR || all >= CODES_AN_HOUR_ALL || (!known && strangers >= STRANGERS_AN_HOUR) {
            return Ok::<_, rusqlite::Error>(());
        }
        db.execute(
            "INSERT OR REPLACE INTO codes VALUES (?1,?2,?3,?4,?5,?6)",
            params![address, from, code_hash(&address, &code), (at + CODE_LIFE) as i64, hour, here + 1],
        )?;
        let text = format!("Your Everybody Paid sign-in code: {code}\nIt works for 10 minutes, once.");
        mail::queue(db, &address, "code", "Your Everybody Paid code", &text, "", at)?;
        Ok(())
    })?;
    app.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Verify {
    email: String,
    code: String,
}

pub async fn verify(
    State(app): State<Shared>,
    Extension(Origin(from)): Extension<Origin>,
    headers: HeaderMap,
    Body(ask): Body<Verify>,
) -> Result<Response> {
    let address = email(&ask.email)?;
    let at = now();
    let from = from.to_string();
    let found = app.store.db.write(|db| {
        let hour = (at / 3600) as i64;
        let (here, all): (u32, u32) = db.query_row(
            "SELECT COALESCE(SUM(CASE WHEN origin=?2 THEN wrong END),0), COALESCE(SUM(wrong),0)
             FROM guesses WHERE email=?1 AND hour=?3",
            params![address, from, hour],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if here >= TRIES_AN_HOUR || all >= TRIES_AN_HOUR_ALL {
            return Ok::<_, rusqlite::Error>(None);
        }
        // The code may be read on the phone and typed elsewhere: any live code of the address counts.
        let right: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM codes WHERE email=?1 AND hash=?2 AND expires>?3)",
            params![address, code_hash(&address, ask.code.trim()), at as i64],
            |r| r.get(0),
        )?;
        if !right {
            db.execute(
                "INSERT INTO guesses VALUES (?1,?2,?3,1)
                 ON CONFLICT (email,origin,hour) DO UPDATE SET wrong=wrong+1",
                params![address, from, hour],
            )?;
            return Ok(None);
        }
        // Used up, but the hourly count of codes stays.
        db.execute("UPDATE codes SET expires=0 WHERE email=?1", [&address])?;
        let known: Option<(String, String)> = db
            .query_row("SELECT id, name FROM users WHERE email=?1", [&address], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((id, name)) = known {
            return Ok(Some((id, name.is_empty())));
        }
        let id = keyring::id("u_").map_err(|_| rusqlite::Error::InvalidQuery)?;
        db.execute(
            "INSERT INTO users (id, email, created) VALUES (?1,?2,?3)",
            params![id, address, at as i64],
        )?;
        Ok(Some((id, true)))
    })?;
    let Some((user, is_new)) = found else {
        return Err(bad("that code is wrong or too old").field("code"));
    };
    finish(&app, &headers, &user, "email", None, json!({"user": {"id": user}, "isNew": is_new}))
}

/// A short name of the device for the list of sessions.
fn device(headers: &HeaderMap) -> String {
    let agent = headers.get(header::USER_AGENT).and_then(|h| h.to_str().ok()).unwrap_or_default();
    let system =
        ["iPhone", "iPad", "Android", "Mac OS X", "Windows", "Linux"].iter().find(|s| agent.contains(**s));
    let browser = ["Edg/", "Firefox", "Chrome", "Safari"].iter().find(|s| agent.contains(**s));
    let name =
        |s: Option<&&str>, other: &str| s.map_or(other.to_string(), |s| s.trim_end_matches('/').into());
    format!("{} on {}", name(browser, "A browser").replace("Edg", "Edge"), name(system, "a device"))
}

fn finish(
    app: &Shared,
    headers: &HeaderMap,
    user: &str,
    strength: &str,
    passkey: Option<&str>,
    body: serde_json::Value,
) -> Result<Response> {
    // A sign-in always starts a new session; the one this browser had ends.
    if let Some(old) = session::token_of(headers) {
        app.store
            .db
            .lock()
            .execute("DELETE FROM sessions WHERE token_hash=?1", [keyring::sha(old.as_bytes())])?;
    }
    let device = device(headers);
    app.store.db.write(|db| {
        let seen: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE user=?1 AND device=?2)",
            params![user, device],
            |r| r.get(0),
        )?;
        let others: bool =
            db.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE user=?1)", [user], |r| r.get(0))?;
        if others && !seen {
            let address: String = db.query_row("SELECT email FROM users WHERE id=?1", [user], |r| r.get(0))?;
            let text = format!(
                "A new sign-in to your Everybody Paid account: {device}.\nIf this was not you, end the session: {}/me",
                app.config.origin
            );
            mail::queue(db, &address, "new_sign_in", "New sign-in", &text, "", now())?;
        }
        Ok::<_, rusqlite::Error>(())
    })?;
    let cookie = session::create(app, user, strength, passkey, &device)?;
    app.wake.notify_one();
    Ok(([(header::SET_COOKIE, cookie)], Json(body)).into_response())
}

pub async fn options(State(app): State<Shared>) -> super::error::Answer {
    let id = keyring::id("ch_")?;
    let challenge = b64(&keyring::random::<32>()?);
    let at = now();
    let db = app.store.db.lock();
    db.execute("DELETE FROM challenges WHERE expires<?1", [at as i64])?;
    db.execute("INSERT INTO challenges VALUES (?1,?2,?3)", params![id, challenge, (at + 120) as i64])?;
    Ok(Json(json!({"challengeId": id, "challenge": challenge, "rpId": app.config.rp_id(),
        "userVerification": "required", "timeout": 120_000})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signed {
    challenge_id: String,
    credential_id: String,
    #[serde(rename = "clientDataJSON")]
    client_data_json: String,
    authenticator_data: String,
    signature: String,
}

pub async fn passkey(
    State(app): State<Shared>,
    headers: HeaderMap,
    Body(signed): Body<Signed>,
) -> Result<Response> {
    let refused = || sign_in("this passkey could not sign you in");
    // Taken out before anything is checked: a challenge works once.
    let challenge: Option<String> = app
        .store
        .db
        .lock()
        .query_row(
            "DELETE FROM challenges WHERE id=?1 AND expires>=?2 RETURNING bytes",
            params![signed.challenge_id, now() as i64],
            |r| r.get(0),
        )
        .optional()?;
    let challenge = challenge.as_deref().and_then(unb64).ok_or_else(refused)?;
    let decode = |text: &str| unb64(text).ok_or_else(refused);
    let assertion = passkey::Assertion {
        client_data: decode(&signed.client_data_json)?,
        authenticator_data: decode(&signed.authenticator_data)?,
        signature: decode(&signed.signature)?,
    };
    let credential = b64(&decode(&signed.credential_id)?);
    let keys: Vec<(String, String, String)> = {
        let db = app.store.db.lock();
        let mut query = db.prepare(
            "SELECT p.id, p.user, p.public_key FROM passkeys p JOIN users u ON u.id=p.user
             WHERE p.credential_id=?1 AND p.state!='removed' AND u.deleted IS NULL",
        )?;
        let rows = query.query_map([&credential], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let found = keys.iter().find(|(_, _, public)| {
        hex::decode(public).is_ok_and(|key| {
            passkey::verify(&assertion, &key, &challenge, &app.config.origin, app.config.rp_id()).is_ok()
        })
    });
    let (key, user, _) = found.ok_or_else(refused)?;
    app.store.db.lock().execute("UPDATE passkeys SET used=?2 WHERE id=?1", params![key, now() as i64])?;
    finish(&app, &headers, user, "passkey", Some(key), json!({"user": {"id": user}}))
}

pub async fn logout(State(app): State<Shared>, session: Session) -> Result<Response> {
    app.store.db.lock().execute("DELETE FROM sessions WHERE id=?1", [&session.id])?;
    let cookie = session::cookie(&app, "", 0);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}
