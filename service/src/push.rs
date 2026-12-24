//! Web Push without a payload: the phone is only woken, and its service worker then asks `/v1/me/money`
//! and shows the amount. Nothing about anybody leaves through the push service. The request is signed
//! with our VAPID key (RFC 8292).
//!
//! The address to call is given by a browser, so only the push services of the four browser makers are
//! accepted; anything else would let a user make this service call a host of his choice.

use std::time::Duration;

use anyhow::{Context, Result};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use rusqlite::params;
use serde_json::{json, Value};

use crate::{news, keyring::b64, store::Store};

/// `true` for a host that is a browser maker's push service.
pub fn allowed(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let plain = host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    plain
        && endpoint.len() <= 1_000
        && (matches!(host, "fcm.googleapis.com" | "web.push.apple.com" | "updates.push.services.mozilla.com")
            || host.ends_with(".notify.windows.com"))
}

#[derive(Clone)]
pub struct Vapid {
    key: SigningKey,
    subject: String,
    http: reqwest::Client,
}

impl Vapid {
    /// `subject` is how a push service reaches the operator: a `mailto:` or `https:` address.
    pub fn new(seed: &[u8; 32], subject: &str) -> Result<Self> {
        let key = SigningKey::from_slice(seed).context("the push key file holds no usable key")?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Vapid { key, subject: subject.to_string(), http })
    }

    /// What the browser subscribes with (`applicationServerKey`).
    pub fn public_key(&self) -> String {
        b64(self.key.verifying_key().to_encoded_point(false).as_bytes())
    }

    fn authorization(&self, endpoint: &str, now: u64) -> String {
        let after = endpoint.strip_prefix("https://").unwrap_or(endpoint);
        let audience = format!("https://{}", after.split('/').next().unwrap_or_default());
        let part = |value: Value| b64(value.to_string().as_bytes());
        let body = format!(
            "{}.{}",
            part(json!({"typ": "JWT", "alg": "ES256"})),
            part(json!({"aud": audience, "exp": now + 12 * 3600, "sub": self.subject}))
        );
        let signature: Signature = self.key.sign(body.as_bytes());
        format!("vapid t={body}.{}, k={}", b64(&signature.to_bytes()), self.public_key())
    }

    /// `false`: the subscription is gone and is to be forgotten.
    async fn wake(&self, endpoint: &str, now: u64) -> Result<bool> {
        let answer = self
            .http
            .post(endpoint)
            .header("Authorization", self.authorization(endpoint, now))
            .header("TTL", "86400")
            .header("Urgency", "high")
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(|e| e.without_url())?;
        Ok(!matches!(answer.status().as_u16(), 404 | 410))
    }
}

/// The phones to wake for what appeared since the last round: whoever was paid, and whoever has an
/// application waiting. Old news wakes nobody.
pub fn due(store: &Store, now: u64) -> Result<Vec<String>> {
    let latest: i64 =
        store.db.lock().query_row("SELECT COALESCE(MAX(id),0) FROM events", [], |r| r.get(0))?;
    let Some(mut after) = store.meta("push_after")?.and_then(|v| v.parse::<i64>().ok()) else {
        store.set_meta("push_after", &latest.to_string())?;
        return Ok(Vec::new());
    };
    let rows: Vec<(i64, String, u32, String, i64)> = {
        let db = store.db.lock();
        let mut query = db.prepare(
            "SELECT id, kind, lot, data, at FROM events WHERE id>?1 AND key LIKE 'entry:%' ORDER BY id LIMIT 200",
        )?;
        let rows =
            query.query_map([after], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut wake = std::collections::BTreeSet::new();
    for (id, kind, lot, data, at) in rows {
        let data: Value = serde_json::from_str(&data).unwrap_or_default();
        let fresh = now < at as u64 + 3_600;
        if fresh && matches!(kind.as_str(), "chain_paid" | "paid_early" | "applied") {
            let snapshot = store.snapshot(data["site"].as_str().unwrap_or_default())?.unwrap_or_default();
            // Not yet in the stored view: the next round comes back to it.
            let Some(list) = news::of(&kind, lot, &data, &snapshot) else { break };
            let db = store.db.lock();
            for one in list.iter().filter(|n| matches!(n.role, "paid" | "asked")) {
                let mut query = db.prepare(
                    "SELECT p.endpoint FROM companies c JOIN members m ON m.company=c.id
                     JOIN push p ON p.user=m.user WHERE c.account=?1 AND m.role IN ('admin','signer')",
                )?;
                for endpoint in query.query_map([&one.account], |r| r.get::<_, String>(0))? {
                    wake.insert(endpoint?);
                }
            }
        }
        after = id;
    }
    store.set_meta("push_after", &after.to_string())?;
    Ok(wake.into_iter().collect())
}

/// Sends the wake-ups, each on its own task so that a slow push service holds nothing up.
pub fn send(store: std::sync::Arc<Store>, vapid: &Vapid, endpoints: Vec<String>, now: u64) {
    for endpoint in endpoints.into_iter().filter(|e| allowed(e)) {
        let (vapid, store) = (vapid.clone(), store.clone());
        tokio::spawn(async move {
            match vapid.wake(&endpoint, now).await {
                Ok(true) => {}
                Ok(false) => forget(&store, &endpoint),
                Err(error) => crate::log::problem("push", &format!("{error:#}")),
            }
        });
    }
}

fn forget(store: &Store, endpoint: &str) {
    if let Err(error) = store.db.lock().execute("DELETE FROM push WHERE endpoint=?1", [endpoint]) {
        crate::log::problem("push", &error.to_string());
    }
}

/// Five devices for a user; the oldest makes room. An address belongs to whoever registered it last.
pub fn subscribe(store: &Store, user: &str, endpoint: &str, now: u64) -> rusqlite::Result<()> {
    store.db.write(|db| {
        db.execute("INSERT OR REPLACE INTO push VALUES (?1,?2,?3)", params![endpoint, user, now as i64])?;
        db.execute(
            "DELETE FROM push WHERE user=?1 AND endpoint NOT IN
             (SELECT endpoint FROM push WHERE user=?1 ORDER BY created DESC, rowid DESC LIMIT 5)",
            [user],
        )?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_push_services_are_called() {
        assert!(allowed("https://web.push.apple.com/abc"));
        assert!(allowed("https://fcm.googleapis.com/fcm/send/x"));
        for other in [
            "http://web.push.apple.com/a",
            "https://localhost/a",
            "https://127.0.0.1/a",
            "https://web.push.apple.com.evil.example/a",
            "https://web.push.apple.com@evil.example/a",
            "https://evil.example/?https://fcm.googleapis.com",
        ] {
            assert!(!allowed(other), "{other}");
        }
    }
}
