//! Who is asking, and what he may do with a company. Membership is read on every request, so a removed
//! member loses the company at once.

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderValue},
};
use rusqlite::{params, OptionalExtension};

use super::{
    error::{not_allowed, not_found, sign_in, ApiError, Result},
    Shared,
};
use crate::{keyring, sponsor::now, store::Store};

pub const COOKIE: &str = "hb_session";
const LIFE: u64 = 30 * 86_400;
/// A new token once a day; the one before stays good for a minute, for requests already under way.
const ROTATE_AFTER: u64 = 86_400;
const OVERLAP: u64 = 60;
/// However often it is used, a session ends after half a year.
const OLDEST: u64 = 180 * 86_400;

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub user: String,
    pub email: String,
    pub strength: String,
    pub passkey: Option<String>,
    /// The passkey of this session waits for approval: it reads nothing of any company.
    pub waiting: bool,
    /// Signed in by mail code while the user has a passkey: only `/v1/me`.
    pub weak: bool,
}

/// Set by the extractor when the token was renewed; a layer puts it on the answer.
#[derive(Clone)]
pub struct Renewed(pub HeaderValue);

pub fn cookie(app: &Shared, token: &str, max_age: u64) -> HeaderValue {
    let secure = if app.config.secure() { "; Secure" } else { "" };
    let value = format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub fn token_of(headers: &header::HeaderMap) -> Option<&str> {
    let all = headers.get_all(header::COOKIE).iter().filter_map(|h| h.to_str().ok());
    all.flat_map(|h| h.split(';')).find_map(|part| part.trim().strip_prefix("hb_session="))
}

/// A new session, returning the cookie for it.
pub fn create(
    app: &Shared,
    user: &str,
    strength: &str,
    passkey: Option<&str>,
    device: &str,
) -> Result<HeaderValue> {
    let token = keyring::token()?;
    let at = now();
    let device: String = device.chars().filter(|c| !c.is_control()).take(160).collect();
    app.store.db.lock().execute(
        "INSERT INTO sessions (id, user, token_hash, strength, passkey, device, created, seen, rotated, expires)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?7,?7,?8)",
        params![
            keyring::id("s_")?,
            user,
            keyring::sha(token.as_bytes()),
            strength,
            passkey,
            device,
            at as i64,
            (at + LIFE) as i64
        ],
    )?;
    Ok(cookie(app, &token, LIFE))
}

fn load(store: &Store, hash: &str, at: u64) -> Result<Option<(Session, u64, bool)>> {
    let db = store.db.lock();
    let found = db
        .query_row(
            "SELECT s.id, s.user, COALESCE(u.email,''), s.strength, s.passkey, s.rotated, s.token_hash=?1,
               COALESCE((SELECT state='waiting' FROM passkeys WHERE id=s.passkey), 0),
               EXISTS(SELECT 1 FROM passkeys WHERE user=s.user AND state='active')
             FROM sessions s JOIN users u ON u.id=s.user
             WHERE u.deleted IS NULL AND s.expires>?2 AND s.created>?3
               AND (s.token_hash=?1 OR (s.prev_hash=?1 AND s.prev_until>?2))",
            params![hash, at as i64, at.saturating_sub(OLDEST) as i64],
            |r| {
                let strength: String = r.get(3)?;
                let has_active: bool = r.get(8)?;
                let weak = strength == "email" && has_active;
                let session = Session {
                    id: r.get(0)?,
                    user: r.get(1)?,
                    email: r.get(2)?,
                    strength,
                    passkey: r.get(4)?,
                    waiting: r.get(7)?,
                    weak,
                };
                Ok((session, r.get::<_, i64>(5)? as u64, r.get::<_, bool>(6)?))
            },
        )
        .optional()?;
    Ok(found)
}

impl FromRequestParts<Shared> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self> {
        let token = token_of(&parts.headers).ok_or_else(|| sign_in("please sign in"))?;
        let at = now();
        let (session, rotated, current) = load(&app.store, &keyring::sha(token.as_bytes()), at)?
            .ok_or_else(|| sign_in("your session has ended, please sign in again"))?;
        let db = app.store.db.lock();
        db.execute(
            "UPDATE sessions SET seen=?2, expires=?3 WHERE id=?1 AND seen<?2-60",
            params![session.id, at as i64, (at + LIFE) as i64],
        )?;
        if current && at >= rotated + ROTATE_AFTER {
            let fresh = keyring::token()?;
            db.execute(
                "UPDATE sessions SET prev_hash=token_hash, prev_until=?2, token_hash=?3, rotated=?4 WHERE id=?1",
                params![session.id, (at + OVERLAP) as i64, keyring::sha(fresh.as_bytes()), at as i64],
            )?;
            if let Some(slot) = parts.extensions.get::<std::sync::Arc<std::sync::OnceLock<Renewed>>>() {
                let _ = slot.set(Renewed(cookie(app, &fresh, LIFE)));
            }
        }
        Ok(session)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Viewer,
    Preparer,
    Signer,
    Admin,
}

impl Role {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "viewer" => Some(Role::Viewer),
            "preparer" => Some(Role::Preparer),
            "signer" => Some(Role::Signer),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Preparer => "preparer",
            Role::Signer => "signer",
            Role::Admin => "admin",
        }
    }
}

impl Session {
    /// Sessions that may read companies at all.
    pub fn strong(&self) -> Result<()> {
        if self.weak {
            return Err(not_allowed("sign in with your passkey").code("passkey_needed"));
        }
        if self.waiting {
            return Err(not_allowed("this device waits for approval by your company").code("device_waiting"));
        }
        Ok(())
    }

    /// The role in a company. A company one does not belong to does not exist.
    pub fn role(&self, store: &Store, company: &str) -> Result<Role> {
        self.strong()?;
        let role: Option<String> = store
            .db
            .lock()
            .query_row(
                "SELECT role FROM members WHERE company=?1 AND user=?2",
                params![company, self.user],
                |r| r.get(0),
            )
            .optional()?;
        role.as_deref().and_then(Role::parse).ok_or_else(|| not_found("there is no such company"))
    }

    pub fn admin(&self, store: &Store, company: &str) -> Result<()> {
        match self.role(store, company)? {
            Role::Admin => Ok(()),
            _ => Err(not_allowed("only an admin of the company may do this")),
        }
    }

    /// May prepare drafts, files and invitations.
    pub fn prepares(&self, store: &Store, company: &str) -> Result<()> {
        match self.role(store, company)? {
            Role::Viewer => Err(not_allowed("your role only reads")),
            _ => Ok(()),
        }
    }

    /// Signs for the company: a member who may sign, with an active passkey that has a rule on the
    /// company account. A rule left on the chain after a demotion counts for nothing here.
    pub fn signs(&self, store: &Store, company: &str) -> Result<()> {
        if !matches!(self.role(store, company)?, Role::Admin | Role::Signer) {
            return Err(not_allowed("only a signer of the company may do this"));
        }
        let has: bool = store.db.lock().query_row(
            "SELECT EXISTS(SELECT 1 FROM passkeys WHERE user=?1 AND company=?2 AND state='active'
             AND rule_id IS NOT NULL)",
            params![self.user, company],
            |r| r.get(0),
        )?;
        if has {
            Ok(())
        } else {
            Err(not_allowed("only a signer of the company may do this"))
        }
    }
}
