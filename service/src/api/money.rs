//! `/v1/sponsor` in the wire format `smart-account-kit` expects, and the calls in flight.

use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use stellar_xdr::{HostFunction, Limits, ReadXdr, SorobanAuthorizationEntry};

use super::{
    error::{bad, not_found, Answer, Result},
    projects, rows,
    session::Session,
    Shared,
};
use crate::{sponsor::Denied, tx};

#[derive(Deserialize)]
pub struct Request {
    func: String,
    #[serde(default)]
    auth: Vec<String>,
}

/// Always 200 with `success`, for signed-in users only. The call is written down before it is sent.
pub async fn sponsor(
    State(app): State<Shared>,
    session: Session,
    Json(request): Json<Request>,
) -> Json<Value> {
    let outcome = async {
        if session.strong().is_err() {
            return Err(Denied { code: "NOT_ALLOWED", message: "sign in with your passkey".into() }.into());
        }
        if request.auth.len() > 8 || request.auth.iter().map(String::len).sum::<usize>() > 64_000 {
            anyhow::bail!("too much to sign for one call");
        }
        let limits = Limits { depth: 64, len: 64_000 };
        let function = HostFunction::from_xdr_base64(&request.func, limits.clone())?;
        let auth = request
            .auth
            .iter()
            .map(|a| Ok(SorobanAuthorizationEntry::from_xdr_base64(a, limits.clone())?))
            .collect::<anyhow::Result<Vec<_>>>()?;
        app.sponsor.submit_for(&session.user, function, auth).await
    }
    .await;
    app.wake.notify_one();
    Json(match outcome {
        Ok(sent) => json!({
            "success": sent.success, "hash": sent.hash,
            "status": if sent.success { "SUCCESS" } else { "FAILED" },
        }),
        Err(error) => {
            let denied = error.downcast_ref::<Denied>();
            let refused = error.downcast_ref::<tx::Refused>();
            let (code, message) = match (denied, refused) {
                (Some(d), _) => (d.code, d.message.clone()),
                (None, Some(r)) => ("SIMULATION_FAILED", r.to_string()),
                _ => {
                    crate::log::problem("sponsor", &format!("{error:#}"));
                    (
                        "FAILED",
                        "the call did not go through; look at the list of calls before trying again".into(),
                    )
                }
            };
            let contract = refused.and_then(|r| r.contract_error);
            json!({"success": false, "errorCode": code, "error": message, "contractError": contract})
        }
    })
}

const ROW: &str = "SELECT json_object('hash',hash,'fn',fn,'lot',lot,'site',site,'by',address,'state',state,
    'at',at,'error',error) FROM submissions";

#[derive(Deserialize)]
pub struct Of {
    site: String,
}

/// The user's own calls on a site, and everybody's if he takes part in its project.
fn party(app: &Shared, session: &Session, site: &str) -> Result<bool> {
    let project: Option<String> = {
        let db = app.store.db.lock();
        rusqlite::OptionalExtension::optional(db.query_row(
            "SELECT id FROM projects WHERE site=?1",
            [site],
            |r| r.get(0),
        ))?
    };
    Ok(project.is_some_and(|p| projects::open(app, session, &p, None).is_ok()))
}

pub async fn list(State(app): State<Shared>, session: Session, Query(of): Query<Of>) -> Answer {
    session.strong()?;
    let all = party(&app, &session, &of.site)?;
    let found = rows(
        &app.store.db.lock(),
        &format!("{ROW} WHERE site=?1 AND (?2 OR user=?3) ORDER BY at DESC, rowid DESC LIMIT 100"),
        rusqlite::params![of.site, all, session.user],
    )?;
    Ok(Json(json!({"items": found, "next": null})))
}

pub async fn one(State(app): State<Shared>, session: Session, Path(hash): Path<String>) -> Answer {
    session.strong()?;
    if hash.len() != 64 {
        return Err(bad("that is no transaction hash"));
    }
    let missing = || not_found("there is no such call");
    let (user, site): (String, String) = {
        let db = app.store.db.lock();
        rusqlite::OptionalExtension::optional(db.query_row(
            "SELECT user, site FROM submissions WHERE hash=?1",
            [&hash],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ))?
        .ok_or_else(missing)?
    };
    if user != session.user && !party(&app, &session, &site)? {
        return Err(missing());
    }
    let found = rows(&app.store.db.lock(), &format!("{ROW} WHERE hash=?1"), [&hash])?;
    Ok(Json(found.into_iter().next().ok_or_else(missing)?))
}
