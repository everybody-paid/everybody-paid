//! Turns events into mail, and dates into reminders. One mail per person, event and stage
//! (`events_sent`), queued in the same transaction, so nothing is sent twice after a restart.

use std::collections::BTreeSet;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::{
    application, calendar,
    config::Config,
    mail, news, keyring,
    store::Store,
    text::{date, money},
};

/// Who of a contract an event is for.
#[derive(Clone, Copy, PartialEq)]
enum To {
    Payer,
    Payee,
    Certifier,
    Client,
    Adjudicator,
    Claimant,
}

use To::*;

fn about(kind: &str) -> Option<(&'static str, &'static [To])> {
    Some(match kind {
        "lot_offered" => ("A contract is offered to you", &[Payee]),
        "lot_accepted" => ("Your contract was accepted", &[Payer, Client]),
        "lot_approved" => ("The client approved a contract", &[Payer, Payee]),
        "invoice_paid" => ("An invoice was paid", &[Payee]),
        "completion_applied" => ("Completion reported: please certify or reject", &[Certifier]),
        "certified" | "certified_by_silence" | "completed_by_date" => ("Completion counts", &[Payer, Payee]),
        "rejected" => ("Completion was rejected", &[Payee]),
        "rejection_contested" | "claim_to_adjudicator" => ("A case waits for a decision", &[Adjudicator]),
        "claimed" => ("A claim was made: please answer", &[Payee]),
        "answered" => ("Your claim was answered", &[Claimant]),
        "claim_decided" | "completion_decided" => ("A case was decided", &[Payer, Payee, Claimant]),
        "claim_withdrawn" => ("A claim was withdrawn", &[Payee]),
        "claim_lapsed" => ("A claim lapsed without a decision", &[Claimant, Payee]),
        "change_proposed" | "change_agreed" => ("A change is proposed", &[Payer, Payee, Client, Certifier]),
        "change_objected" | "change_done" => ("A change was settled", &[Payer, Payee, Client, Certifier]),
        "released" => ("Money was paid out", &[Payee, Payer]),
        "payout_failed" => ("A payment could not be delivered", &[Payee]),
        "defects_over" => ("A defects period ended", &[Payer, Payee]),
        "applied" => ("An application for payment waits for you", &[Payer]),
        "application_returned" => ("Your application was sent back", &[Payee]),
        "application_withdrawn" => ("An application was withdrawn", &[Payer]),
        "paid_early" => ("You were paid early", &[Payee]),
        // Everybody hears his own amount: see `payment_mails`.
        "chain_paid" => ("", &[]),
        _ => return None,
    })
}

#[derive(Clone)]
pub struct Person {
    pub user: String,
    pub email: String,
}

/// Members of the company behind `account` who can act, filtered by their mail settings.
fn people(db: &Connection, account: &str, setting: &str) -> rusqlite::Result<Vec<Person>> {
    let column = if setting == "reminders" { "reminders" } else { "activity" };
    let mut query = db.prepare(&format!(
        "SELECT u.id, u.email FROM companies c JOIN members m ON m.company=c.id JOIN users u ON u.id=m.user
         LEFT JOIN preferences p ON p.user=u.id
         WHERE c.account=?1 AND m.role IN ('admin','signer') AND u.deleted IS NULL AND COALESCE(p.{column},1)=1"
    ))?;
    let rows = query.query_map([account], |r| Ok(Person { user: r.get(0)?, email: r.get(1)? }))?;
    rows.collect()
}

fn lot_of(snapshot: &Value, id: u32) -> Option<&Value> {
    snapshot["lots"].as_array()?.iter().find(|l| l["id"].as_u64() == Some(u64::from(id)))
}

fn accounts(snapshot: &Value, lot: u32, who: &[To], claimant: Option<&str>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let text = |v: &Value| v.as_str().map(String::from);
    let lot = lot_of(snapshot, lot);
    for to in who {
        let account = match to {
            Payer => lot.and_then(|l| text(&l["payer"])),
            Payee => lot.and_then(|l| text(&l["terms"]["payee"])),
            Certifier => lot.and_then(|l| text(&l["terms"]["certifier"])),
            Client => text(&snapshot["client"]),
            Claimant => claimant.map(String::from),
            Adjudicator => {
                found.extend(
                    snapshot["terms"]["adjudicators"].as_array().into_iter().flatten().filter_map(text),
                );
                None
            }
        };
        found.extend(account);
    }
    found
}

/// The link that ends reminder and activity mail for one person.
pub fn unsubscribe_link(config: &Config, key: &[u8], user: &str) -> String {
    let token =
        format!("{user}.{}", keyring::b64(&keyring::sign(key, format!("unsubscribe:{user}").as_bytes())));
    format!("{}/v1/unsubscribe/{token}", config.origin)
}

struct Message<'a> {
    subject: &'a str,
    lines: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn deliver(
    db: &Connection,
    config: &Config,
    key: &[u8],
    person: &Person,
    event: &str,
    stage: &str,
    message: &Message,
    now: u64,
) -> rusqlite::Result<bool> {
    let new = db.execute(
        "INSERT OR IGNORE INTO events_sent VALUES (?1,?2,?3,?4)",
        params![event, person.user, stage, now as i64],
    )?;
    if new == 0 {
        return Ok(false);
    }
    let stop = unsubscribe_link(config, key, &person.user);
    let body = format!(
        "{}\n\nStellar test network: test money, no legal effect.\nStop these mails: {stop}\n",
        message.lines.join("\n")
    );
    let subject = format!("Everybody Paid: {}", message.subject);
    mail::queue(db, &person.email, event, &subject, &body, &stop, now)
}

fn project_of(db: &Connection, site: &str) -> rusqlite::Result<Option<(String, String)>> {
    db.query_row("SELECT id, name FROM projects WHERE site=?1", [site], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Handles the events that are waiting. Returns how many mails were queued.
pub fn events(store: &Store, config: &Config, key: &[u8], now: u64) -> Result<usize> {
    let mut queued = 0;
    // Passed over events stay waiting; the next run sees them again.
    let mut after = 0;
    loop {
        let batch: Vec<(i64, String, String, u32, String)> = {
            let db = store.db.lock();
            let mut query = db.prepare(
                "SELECT id, key, kind, lot, data FROM events WHERE handled=0 AND id>?1 ORDER BY id LIMIT 200",
            )?;
            let rows =
                query.query_map([after], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if batch.is_empty() {
            return Ok(queued);
        }
        for (id, event, kind, lot, data) in batch {
            after = id;
            let data: Value = serde_json::from_str(&data).unwrap_or_default();
            let site = data["site"].as_str().unwrap_or_default();
            let snapshot = if site.is_empty() { None } else { store.snapshot(site)? };
            // The contract may be newer than the stored view: wait for the next reading, at most a day.
            let unread = lot > 0 && snapshot.as_ref().is_none_or(|s| lot_of(s, lot).is_none());
            let fresh = data["at"].as_u64().is_some_and(|at| now < at + 86_400);
            if about(&kind).is_some() && !site.is_empty() && unread && fresh {
                continue;
            }
            queued += store.db.write(|db| {
                let mut count = 0;
                if let (Some((subject, who)), Some(snapshot), Some((project, name))) =
                    (about(&kind), &snapshot, project_of(db, site)?)
                {
                    let claimant = claimant(snapshot, lot, &data);
                    let mut lines = vec![format!("{name}, contract {lot}")];
                    if let Some(amount) = data["amounts"].as_array().and_then(|a| amount_of(&kind, a)) {
                        lines.push(format!("Amount: {} test USDC", money(amount)));
                    }
                    lines.push(format!("{}/projects/{project}/lots/{lot}", config.origin));
                    let message = Message { subject, lines };
                    for account in accounts(snapshot, lot, who, claimant.as_deref()) {
                        for person in people(db, &account, "activity")? {
                            count +=
                                usize::from(deliver(db, config, key, &person, &event, "now", &message, now)?);
                        }
                    }
                    let occasion = Occasion { event: &event, lot, name: &name, project: &project, snapshot };
                    count += match kind.as_str() {
                        "chain_paid" => payment_mails(db, config, key, &occasion, &data, now)?,
                        "applied" => left_out_mails(db, config, key, &occasion, now)?,
                        _ => 0,
                    };
                }
                db.execute("UPDATE events SET handled=1 WHERE id=?1", [id])?;
                Ok::<_, rusqlite::Error>(count)
            })?;
        }
    }
}

/// What the mails of one entry have in common.
struct Occasion<'a> {
    event: &'a str,
    lot: u32,
    name: &'a str,
    project: &'a str,
    snapshot: &'a Value,
}

/// After a payment each company reads its own amount, and the payer how far his money went.
fn payment_mails(
    db: &Connection,
    config: &Config,
    key: &[u8],
    about: &Occasion,
    data: &Value,
    now: u64,
) -> rusqlite::Result<usize> {
    let Some(list) = news::of("chain_paid", about.lot, data, about.snapshot) else { return Ok(0) };
    let companies = list.iter().filter(|n| n.role == "paid").count();
    let proof =
        format!("{}/proof/{}/{}", config.origin, data["site"].as_str().unwrap_or_default(), data["seq"]);
    let mut count = 0;
    for one in list.iter().filter(|n| matches!(n.role, "paid" | "payer")) {
        let Some(amount) = one.amount else { continue };
        let subject = match (one.role, one.waiting) {
            ("paid", false) => format!("You were paid {} test USDC", money(amount)),
            ("paid", true) => format!("{} test USDC wait for you", money(amount)),
            _ => format!("Your payment reached {companies} {}", if companies == 1 { "company" } else { "companies" }),
        };
        let mut lines = vec![format!("{}, contract {}", about.name, one.lot)];
        lines.push(format!("Amount: {} test USDC", money(amount)));
        if let Some(kept) = one.holdback.filter(|kept| *kept > 0) {
            lines.push(format!("Kept back for you in the holdback account: {}", money(kept)));
        }
        if one.waiting {
            lines.push(
                "Your receiving address could not take it. It is kept in your name; name another one:".into(),
            );
            lines.push(format!("{}/projects/{}/lots/{}", config.origin, about.project, one.lot));
        }
        lines.push(format!("Proof: {proof}"));
        let message = Message { subject: &subject, lines };
        let stage = format!("{} {}", one.role, one.lot);
        for person in people(db, &one.account, "activity")? {
            count += usize::from(deliver(db, config, key, &person, about.event, &stage, &message, now)?);
        }
    }
    Ok(count)
}

/// A company that applied and is not in the application above hears it, with the reason given.
fn left_out_mails(
    db: &Connection,
    config: &Config,
    key: &[u8],
    about: &Occasion,
    now: u64,
) -> rusqlite::Result<usize> {
    let all = application::of(about.snapshot);
    let Some(above) = all.iter().find(|a| a.lot == about.lot) else { return Ok(0) };
    let manifest: Option<String> = db
        .query_row(
            "SELECT manifest FROM bundles WHERE doc=?1 AND lot=?2 AND kind='application'",
            params![above.doc, above.lot],
            |r| r.get(0),
        )
        .optional()?;
    let manifest: Value = manifest.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
    let mut count = 0;
    for &below in &above.left_out {
        let mut lines = vec![format!("{}, contract {below}", about.name)];
        if let Some(reason) = manifest["reasons"][below.to_string()].as_str() {
            lines.push(format!("The reason given: {reason}"));
        }
        lines.push("The client sees that you were left out. You can still be paid directly.".into());
        lines.push(format!("{}/projects/{}/lots/{below}", config.origin, about.project));
        let message = Message { subject: "You were left out of an application", lines };
        let stage = format!("left out {below}");
        for account in accounts(about.snapshot, below, &[Payee], None) {
            for person in people(db, &account, "activity")? {
                count += usize::from(deliver(db, config, key, &person, about.event, &stage, &message, now)?);
            }
        }
    }
    Ok(count)
}

fn claimant(snapshot: &Value, lot: u32, data: &Value) -> Option<String> {
    let case: u64 = data["amounts"][0].as_str()?.parse().ok()?;
    let found = snapshot["cases"].as_array()?.iter().find(|c| c["id"].as_u64() == Some(case))?;
    (found["lot"].as_u64() == Some(u64::from(lot))).then(|| found["by"].as_str().map(String::from))?
}

fn amount_of(kind: &str, amounts: &[Value]) -> Option<i128> {
    let index = match kind {
        "invoice_paid" | "released" | "certified" => 0,
        "certified_by_silence" | "completed_by_date" | "claimed" | "applied" => 1,
        "paid_early" => 2,
        _ => return None,
    };
    amounts.get(index)?.as_str()?.parse().ok()
}

/// The warnings before a date, in days, and who gets them.
fn warnings(what: &str) -> Option<(&'static [u64], &'static [To], &'static str)> {
    Some(match what {
        "certified_by_silence" => (&[7, 1], &[Certifier], "certify"),
        "claim_to_adjudicator" => (&[3, 1], &[Payee], "answer"),
        "next_adjudicator" | "claim_lapsed" => (&[3, 1], &[Adjudicator], "decide"),
        "objection_ends" => (&[1], &[Payer, Payee, Client], "object"),
        "completed_by_date" | "defects_over" => (&[30, 7, 1], &[Payer, Payee, Certifier], ""),
        "application_runs_out" => (&[3], &[Payer, Payee], ""),
        _ => return None,
    })
}

/// The one warning that is due now: the nearest, and none that is longer than the period itself.
fn stage(days: &[u64], period: Option<u64>, left: u64, day: u64) -> Option<u64> {
    days.iter().copied().filter(|n| period.is_none_or(|p| n * day < p)).filter(|n| left <= n * day).min()
}

/// Queues the reminders that are due for every open project.
pub fn dates(store: &Store, config: &Config, key: &[u8], now: u64) -> Result<usize> {
    let sites: Vec<(String, String, String)> = {
        let db = store.db.lock();
        let mut query = db.prepare("SELECT id, name, site FROM projects WHERE site IS NOT NULL")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut queued = 0;
    for (project, name, site) in sites {
        let Some(snapshot) = store.snapshot(&site)? else { continue };
        for event in calendar::of(&snapshot) {
            let Some((days, who, period)) = warnings(event.what) else { continue };
            let period = snapshot["terms"]["periods"][period].as_str().and_then(|p| p.parse().ok());
            let Some(left) = event.at.checked_sub(now).filter(|left| *left > 0) else { continue };
            let Some(days) = stage(days, period, left, config.seconds_per_day) else { continue };
            let id = format!("date:{site}:{}:{}:{}", event.lot, event.what, event.at);
            let message = Message {
                subject: "A date is coming",
                lines: vec![
                    format!("{name}, contract {}", event.lot),
                    format!("{}: {}", date(event.at), event.text),
                    format!("{}/projects/{project}/lots/{}", config.origin, event.lot),
                ],
            };
            queued += store.db.write(|db| {
                let mut count = 0;
                for account in accounts(&snapshot, event.lot, who, None) {
                    for person in people(db, &account, "reminders")? {
                        let stage = days.to_string();
                        count += usize::from(deliver(db, config, key, &person, &id, &stage, &message, now)?);
                    }
                }
                Ok::<_, rusqlite::Error>(count)
            })?;
        }
    }
    Ok(queued)
}

#[cfg(test)]
mod tests {
    use super::stage;

    #[test]
    fn the_nearest_warning_once_and_none_longer_than_the_period() {
        let day = 86_400;
        assert_eq!(stage(&[7, 1], Some(14 * day), 8 * day, day), None);
        assert_eq!(stage(&[7, 1], Some(14 * day), 6 * day, day), Some(7));
        assert_eq!(stage(&[7, 1], Some(14 * day), day / 2, day), Some(1));
        assert_eq!(stage(&[7, 1], Some(5 * day), 4 * day, day), None);
    }
}
