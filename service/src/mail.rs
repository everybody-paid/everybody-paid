//! Mail through a queue. An address that refuses or bounces is not written to again. Two senders: a
//! folder of `.eml` files, and Scribase's HTTP interface.

use std::{fs, path::PathBuf, time::Duration};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

use crate::{config::Config, events, keyring, store::Store};

pub struct Mail<'a> {
    pub id: &'a str,
    pub to: &'a str,
    pub subject: &'a str,
    pub text: &'a str,
    pub unsubscribe: &'a str,
}

/// Why a mail did not go out.
pub enum Failed {
    /// The address or the message was refused: never again.
    Refused(String),
    /// Try later.
    Later(String),
}

pub trait Mailer: Send + Sync {
    fn send(&self, mail: Mail<'_>) -> impl std::future::Future<Output = Result<(), Failed>> + Send;
}

pub enum Sender {
    Folder { folder: PathBuf, from: String },
    Scribase { url: String, key: String, from: String, http: reqwest::Client },
}

impl Sender {
    pub fn from_config(config: &Config) -> Result<Self> {
        let from = config.mail_from.clone();
        if let Some(folder) = config.mail.strip_prefix("file:") {
            fs::create_dir_all(folder).context("cannot create the mail folder")?;
            return Ok(Sender::Folder { folder: folder.into(), from });
        }
        if config.mail != "scribase" || config.mail_key.0.is_empty() {
            bail!("HOLDBACK_MAIL is `file:<folder>`, or `scribase` with SCRIBASE_MAIL_SEND_KEY set");
        }
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Sender::Scribase { url: config.mail_url.clone(), key: config.mail_key.0.clone(), from, http })
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn html(text: &str) -> String {
    let lines: String = text.lines().map(|l| format!("<p dir=\"auto\">{}</p>", escape(l))).collect();
    format!("<!doctype html><meta charset=\"utf-8\">{lines}")
}

/// A header value: no line breaks, and encoded if it is not plain ASCII.
fn header(value: &str) -> String {
    use base64::Engine;
    let clean: String = value.chars().filter(|c| !c.is_control()).collect();
    if clean.is_ascii() {
        return clean;
    }
    format!("=?UTF-8?B?{}?=", base64::engine::general_purpose::STANDARD.encode(clean))
}

impl Mailer for Sender {
    async fn send(&self, mail: Mail<'_>) -> Result<(), Failed> {
        match self {
            Sender::Folder { folder, from } => {
                let mut out = format!(
                    "From: {}\r\nTo: {}\r\nSubject: {}\r\nMessage-ID: <{}@holdback>\r\nMIME-Version: 1.0\r\n\
                     Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n",
                    header(from),
                    header(mail.to),
                    header(mail.subject),
                    mail.id
                );
                if !mail.unsubscribe.is_empty() {
                    out += &format!(
                        "List-Unsubscribe: <{}>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n",
                        mail.unsubscribe
                    );
                }
                out += "\r\n";
                out += &mail.text.replace('\n', "\r\n");
                // The same mail sent twice writes the same file.
                fs::write(folder.join(format!("{}.eml", mail.id)), out)
                    .map_err(|e| Failed::Later(e.to_string()))
            }
            Sender::Scribase { url, key, from, http } => {
                let mut body = json!({"from": from, "to": [mail.to], "subject": mail.subject,
                    "text": mail.text, "html": html(mail.text)});
                if !mail.unsubscribe.is_empty() {
                    body["headers"] = json!({"List-Unsubscribe": format!("<{}>", mail.unsubscribe),
                        "List-Unsubscribe-Post": "List-Unsubscribe=One-Click"});
                }
                let answer = http
                    .post(url)
                    .bearer_auth(key)
                    .header("Idempotency-Key", mail.id)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| Failed::Later(e.without_url().to_string()))?;
                let status = answer.status();
                if status.is_success() {
                    Ok(())
                } else if matches!(status.as_u16(), 400 | 422) {
                    Err(Failed::Refused(format!("HTTP {status}")))
                } else {
                    // A wrong key or a limit is our fault, not the address's.
                    Err(Failed::Later(format!("HTTP {status}")))
                }
            }
        }
    }
}

/// Mails in a day to people without an account here, codes and invitations together: nobody shall use us to flood others.
const STRANGER_MAILS_A_DAY: i64 = 400;

/// Puts a mail into the queue, unless the address is suppressed or strangers had enough mail today.
pub fn queue(
    db: &Connection,
    to: &str,
    event: &str,
    subject: &str,
    body: &str,
    unsubscribe: &str,
    now: u64,
) -> rusqlite::Result<bool> {
    let stopped: Option<String> =
        db.query_row("SELECT why FROM suppressions WHERE email=?1", [to], |r| r.get(0)).optional()?;
    if stopped.is_some() {
        return Ok(false);
    }
    let known: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM users WHERE email=?1)", [to], |r| r.get(0))?;
    if !known {
        let strangers: i64 = db.query_row(
            "SELECT COUNT(*) FROM outbox WHERE created>?1 AND \"to\" NOT IN
             (SELECT email FROM users WHERE email IS NOT NULL)",
            [now.saturating_sub(86_400) as i64],
            |r| r.get(0),
        )?;
        if strangers >= STRANGER_MAILS_A_DAY {
            return Ok(false);
        }
    }
    let id = keyring::id("m_").map_err(|_| rusqlite::Error::InvalidQuery)?;
    db.execute(
        "INSERT INTO outbox (id, \"to\", event, subject, body, unsubscribe, state, next, created)
         VALUES (?1,?2,?3,?4,?5,?6,'queued',?7,?7)",
        params![id, to, event, subject, body, unsubscribe, now as i64],
    )?;
    Ok(true)
}

/// Waits before the second, third and fourth attempt.
const WAITS: [u64; 3] = [10, 60, 600];

struct Due {
    id: String,
    to: String,
    event: String,
    subject: String,
    body: String,
    unsubscribe: String,
    tries: u32,
}

/// At start: what was being sent when the service stopped is tried again, under the same id.
pub fn recover(store: &Store) -> Result<()> {
    store.db.lock().execute("UPDATE outbox SET state='queued' WHERE state='sending'", [])?;
    Ok(())
}

/// The most that goes out in one round.
pub const ROUND: usize = 100;

/// Sends what is due. Returns how many went out.
pub async fn flush(store: &Store, sender: &impl Mailer, now: u64) -> Result<usize> {
    let due: Vec<Due> = {
        let db = store.db.lock();
        let mut query = db.prepare(
            "SELECT id, \"to\", event, subject, body, unsubscribe, tries FROM outbox
             WHERE state='queued' AND next<=?1 ORDER BY event='code' DESC, created LIMIT 100",
        )?;
        let rows = query.query_map([now as i64], |r| {
            Ok(Due {
                id: r.get(0)?,
                to: r.get(1)?,
                event: r.get(2)?,
                subject: r.get(3)?,
                body: r.get(4)?,
                unsubscribe: r.get(5)?,
                tries: r.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut sent = 0;
    for mail in due {
        store.db.lock().execute("UPDATE outbox SET state='sending' WHERE id=?1", [&mail.id])?;
        let outcome = sender
            .send(Mail {
                id: &mail.id,
                to: &mail.to,
                subject: &mail.subject,
                text: &mail.body,
                unsubscribe: &mail.unsubscribe,
            })
            .await;
        match outcome {
            Ok(()) => {
                // The text is not kept: it may hold a sign-in code or a link.
                store.db.lock().execute("UPDATE outbox SET state='sent', body='' WHERE id=?1", [&mail.id])?;
                sent += 1;
            }
            Err(Failed::Refused(why)) => {
                // An invitation carries words of a stranger: its refusal says nothing about the address.
                if mail.event != "invited" {
                    suppress(store, &mail.to, "refused", &mail.event, now)?;
                }
                store.db.lock().execute(
                    "UPDATE outbox SET state='failed', body='', error=?2 WHERE id=?1",
                    params![mail.id, why],
                )?;
            }
            Err(Failed::Later(why)) => {
                let (state, next) = match WAITS.get(mail.tries as usize) {
                    Some(wait) => ("queued", now + wait),
                    None => ("failed", now),
                };
                store.db.lock().execute(
                    "UPDATE outbox SET state=?2, tries=tries+1, next=?3, error=?4,
                     body=CASE WHEN ?2='failed' THEN '' ELSE body END WHERE id=?1",
                    params![mail.id, state, next as i64, why],
                )?;
            }
        }
    }
    Ok(sent)
}

/// Stops writing to an address. If it had been invited, the sender finds that in his inbox.
pub fn suppress(store: &Store, email: &str, why: &str, event: &str, now: u64) -> Result<()> {
    store.db.write(|db| {
        db.execute("INSERT OR IGNORE INTO suppressions VALUES (?1,?2,?3)", params![email, why, now as i64])?;
        events::add(db, &format!("bounce:{email}:{event}"), "bounced", None, 0, &json!({}), now)?;
        Ok::<_, rusqlite::Error>(())
    })?;
    Ok(())
}
