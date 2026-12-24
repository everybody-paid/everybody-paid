//! Members, their devices, and which passkeys sign for the company. All signers are equal on the chain:
//! each can sign everything the company can, and add or remove the others.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{
    companies::{keeps_an_admin, role_named},
    error::{email, exists, mismatch, not_allowed, not_found, Answer, ApiError, Body, Result},
    invitations, rows,
    session::Session,
    Shared,
};
use crate::{accounts, keyring};

#[derive(Deserialize)]
pub struct Invite {
    email: String,
    role: String,
}

pub async fn invite(
    State(app): State<Shared>,
    session: Session,
    Path(company): Path<String>,
    Body(body): Body<Invite>,
) -> Answer {
    session.admin(&app.store, &company)?;
    let address = email(&body.email)?;
    let role = role_named(&body.role)?;
    let member: bool = app.store.db.lock().query_row(
        "SELECT EXISTS(SELECT 1 FROM members m JOIN users u ON u.id=m.user WHERE m.company=?1 AND u.email=?2)",
        params![company, address],
        |r| r.get(0),
    )?;
    if member {
        return Err(exists("that person is a member already"));
    }
    invitations::create(
        &app,
        &session,
        &invitations::New {
            kind: "member",
            email: address,
            company,
            project: None,
            role: role.name(),
            draft: None,
            message: String::new(),
        },
    )
}

#[derive(Deserialize)]
pub struct Change {
    role: String,
}

fn rules_of(db: &rusqlite::Connection, company: &str, user: &str) -> Result<Vec<serde_json::Value>> {
    Ok(rows(
        db,
        "SELECT json_object('passkeyId',id,'ruleId',rule_id,'label',label) FROM passkeys
         WHERE company=?1 AND user=?2 AND rule_id IS NOT NULL",
        [company, user],
    )?)
}

pub async fn set_role(
    State(app): State<Shared>,
    session: Session,
    Path((company, user)): Path<(String, String)>,
    Body(body): Body<Change>,
) -> Answer {
    session.admin(&app.store, &company)?;
    let role = role_named(&body.role)?;
    let rules = app.store.db.write(|db| {
        if role.name() != "admin" {
            keeps_an_admin(db, &company, &user)?;
        }
        let done = db.execute(
            "UPDATE members SET role=?3 WHERE company=?1 AND user=?2",
            params![company, user, role.name()],
        )?;
        if done == 0 {
            return Err(not_found("there is no such member"));
        }
        // A viewer or preparer must not keep a key that signs.
        if matches!(role.name(), "viewer" | "preparer") {
            rules_of(db, &company, &user)
        } else {
            Ok::<_, ApiError>(vec![])
        }
    })?;
    Ok(Json(json!({"rulesToRemove": rules})))
}

pub async fn remove(
    State(app): State<Shared>,
    session: Session,
    Path((company, user)): Path<(String, String)>,
) -> Answer {
    if user == session.user {
        session.role(&app.store, &company)?;
    } else {
        session.admin(&app.store, &company)?;
    }
    let rules = app.store.db.write(|db| {
        keeps_an_admin(db, &company, &user)?;
        let done = db.execute("DELETE FROM members WHERE company=?1 AND user=?2", params![company, user])?;
        if done == 0 {
            return Err(not_found("there is no such member"));
        }
        let rules = rules_of(db, &company, &user)?;
        db.execute(
            "DELETE FROM passkeys WHERE company=?1 AND user=?2 AND rule_id IS NULL",
            params![company, user],
        )?;
        db.execute(
            "UPDATE passkeys SET state='removed' WHERE company=?1 AND user=?2",
            params![company, user],
        )?;
        Ok::<_, ApiError>(rules)
    })?;
    Ok(Json(json!({"rulesToRemove": rules})))
}

/// An admin lets the new device of a member who does not sign read the company.
pub async fn approve_device(
    State(app): State<Shared>,
    session: Session,
    Path((company, passkey)): Path<(String, String)>,
) -> Result<StatusCode> {
    session.admin(&app.store, &company)?;
    let done = app.store.db.lock().execute(
        "UPDATE passkeys SET state='active' WHERE id=?1 AND company=?2 AND state='waiting' AND user!=?3
         AND EXISTS(SELECT 1 FROM members m WHERE m.company=?2 AND m.user=passkeys.user
           AND m.role IN ('preparer','viewer'))",
        params![passkey, company, session.user],
    )?;
    if done == 0 {
        return Err(not_allowed(
            "only a waiting device of somebody else who does not sign can be approved here",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signer {
    passkey_id: String,
    rule_id: u32,
    #[serde(default)]
    tx: String,
}

/// After `add_context_rule` on the company account: the service reads the rule and only then counts the
/// passkey as a signer.
pub async fn add_signer(
    State(app): State<Shared>,
    session: Session,
    Path(company): Path<String>,
    Body(body): Body<Signer>,
) -> Result<StatusCode> {
    session.signs(&app.store, &company)?;
    let found: Option<(String, String, Option<String>)> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT p.public_key, p.credential_id, c.account FROM passkeys p
             JOIN companies c ON c.id=?2 JOIN members m ON m.company=c.id AND m.user=p.user
             WHERE p.id=?1 AND p.state!='removed' AND m.role IN ('admin','signer')",
            params![body.passkey_id, company],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (public, credential, account) =
        found.ok_or_else(|| not_found("there is no such passkey of a member who may sign"))?;
    let account = account.ok_or_else(|| mismatch("the company has no account yet"))?;
    let credential = keyring::unb64(&credential).unwrap_or_default();
    let rule = accounts::rule(&app.chain, &account, body.rule_id).await?;
    if !rule.is_some_and(|rule| accounts::holds(&rule, &public, &credential)) {
        return Err(mismatch("the account has no such rule for this passkey").field("ruleId"));
    }
    app.store.db.lock().execute(
        "UPDATE passkeys SET state='active', company=?2, rule_id=?3 WHERE id=?1",
        params![body.passkey_id, company, body.rule_id],
    )?;
    crate::log::line("signer", json!({"company": company, "rule": body.rule_id, "tx": body.tx.len()}));
    Ok(StatusCode::NO_CONTENT)
}

/// After `remove_context_rule`: checked on the chain, then the passkey no longer counts.
pub async fn remove_signer(
    State(app): State<Shared>,
    session: Session,
    Path((company, passkey)): Path<(String, String)>,
) -> Result<StatusCode> {
    session.signs(&app.store, &company)?;
    let found: Option<(u32, String)> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT p.rule_id, c.account FROM passkeys p JOIN companies c ON c.id=p.company
             WHERE p.id=?1 AND p.company=?2 AND p.rule_id IS NOT NULL AND c.account IS NOT NULL",
            params![passkey, company],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (rule, account) = found.ok_or_else(|| not_found("there is no such signer"))?;
    if accounts::rule(&app.chain, &account, rule).await?.is_some() {
        return Err(mismatch("the rule is still on the account; remove it there first"));
    }
    app.store.db.write(|db| {
        db.execute("DELETE FROM passkeys WHERE id=?1 AND state='removed'", [&passkey])?;
        // Somebody who stays as a reader keeps his sign-in; anybody else waits for approval again.
        db.execute(
            "UPDATE passkeys SET rule_id=NULL, state=CASE WHEN EXISTS(SELECT 1 FROM members m
             WHERE m.company=passkeys.company AND m.user=passkeys.user AND m.role IN ('preparer','viewer'))
             THEN 'active' ELSE 'waiting' END WHERE id=?1",
            [&passkey],
        )?;
        db.execute("DELETE FROM sessions WHERE passkey=?1", [&passkey])?;
        Ok::<_, ApiError>(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}
