//! One company's money on a project: what arrived, what has a date, and what waits for somebody. Dates are
//! the contract's own. An application that is not paid is never called expected money.

use serde::Serialize;
use serde_json::Value;

use crate::{
    application::{self, Application},
    payment::Payment,
    store::Stored,
    views::Project,
};

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Dated {
    pub at: u64,
    pub amount: String,
    pub project_id: String,
    pub project: String,
    pub lot: u32,
    /// `due` (can be sent now), `defects_end`, `certified_by_silence` or `long_stop`.
    pub rule: &'static str,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub amount: String,
    /// The sum asked for, the shares below included. Empty for a claim.
    pub gross: Option<String>,
    /// The company whose turn it is, if the service knows its name.
    pub on_whom: Option<String>,
    /// `application`, `claim`, or `bought`: you paid it early and get it with the invoice.
    pub reason: &'static str,
    pub project_id: String,
    pub project: String,
    pub lot: u32,
    pub until: Option<u64>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Received {
    pub at: u64,
    pub amount: String,
    pub project_id: String,
    pub project: String,
    pub lot: u32,
    pub seq: u32,
    /// Still in the account, in your name: the token refused your receiver.
    pub waiting: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Money {
    pub dated: Vec<Dated>,
    pub waiting: Vec<Waiting>,
    pub received: Vec<Received>,
}

fn number(value: &Value) -> u64 {
    value.as_str().and_then(|s| s.parse().ok()).or_else(|| value.as_u64()).unwrap_or(0)
}

fn amount(value: &Value) -> i128 {
    value.as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// Who has to act for an application to be paid: climb as far as it is included, then it is the payer.
fn on_whom(project: &Project, all: &[Application], start: u32, now: u64) -> Option<String> {
    let mut lot = start;
    // The contract allows few levels; the bound only guards against a broken view.
    for _ in 0..16 {
        let parent = project.lot(lot)?["parent"].as_u64().and_then(|p| u32::try_from(p).ok());
        match application::locked_by(all, parent, lot, now) {
            Some(above) => lot = above.lot,
            None => break,
        }
    }
    let payer = project.lot(lot)?["payer"].as_str()?.to_string();
    project.name_of(&payer)
}

/// Adds what `account` has on this project.
pub fn add(money: &mut Money, project: &Project, account: &str, entries: &[Stored], now: u64) {
    let Some(snapshot) = &project.snapshot else { return };
    let all = application::of(snapshot);
    let certify = number(&snapshot["terms"]["periods"]["certify"]);
    let mut mine = Vec::new();
    for lot in project.chain_lots() {
        if lot["terms"]["payee"].as_str() != Some(account) {
            continue;
        }
        let id = number(&lot["id"]) as u32;
        mine.push(id);
        let terms = &lot["terms"];
        let (held, due) = (amount(&lot["held"]), amount(&lot["due"]));
        let first = held * i128::from(number(&terms["first_bps"])) / 10_000;
        let defects = number(&terms["defects"]);
        let mut date = |at: u64, value: i128, rule: &'static str| {
            if value > 0 && at > 0 {
                money.dated.push(Dated {
                    at,
                    amount: value.to_string(),
                    project_id: project.id.clone(),
                    project: project.name.clone(),
                    lot: id,
                    rule,
                });
            }
        };
        date(now, due, "due");
        // Status numbers of the contract: 1 open, 2 completion reported, 3 defects period.
        match number(&lot["status"]) {
            1 => {
                let long_stop = number(&terms["long_stop"]);
                date(long_stop, first, "long_stop");
                date(long_stop + defects, held - first, "long_stop");
            }
            2 => {
                let at = number(&lot["applied_at"]) + certify;
                date(at, first, "certified_by_silence");
                date(at + defects, held - first, "certified_by_silence");
            }
            3 => date(number(&lot["defects_end"]), held, "defects_end"),
            _ => {}
        }
        let mut wait = |value: i128,
                        gross: Option<String>,
                        on_whom: Option<String>,
                        reason: &'static str,
                        until: Option<u64>| {
            money.waiting.push(Waiting {
                amount: value.to_string(),
                gross,
                on_whom,
                reason,
                project_id: project.id.clone(),
                project: project.name.clone(),
                lot: id,
                until,
            });
        };
        if amount(&lot["reserved"]) > 0 {
            let judge = snapshot["terms"]["adjudicators"][0].as_str().and_then(|a| project.name_of(a));
            wait(amount(&lot["reserved"]), None, judge, "claim", None);
        }
        // Who has sold an application has had his money.
        if let Some(one) = all.iter().find(|a| a.lot == id && a.live(now) && a.sold_to.is_none()) {
            let next = on_whom(project, &all, id, now);
            let gross = Some(one.gross().to_string());
            wait(one.least(), gross, next, "application", Some(one.valid_until));
        }
    }
    // What was bought from the companies below comes back with the invoice.
    let mut bought = Vec::new();
    for lot in project.chain_lots() {
        if lot["payer"].as_str() != Some(account) {
            continue;
        }
        let id = number(&lot["id"]) as u32;
        bought.push(id);
        let sold = all.iter().find(|a| a.lot == id && a.live(now) && a.sold_to.as_deref() == Some(account));
        if let Some(one) = sold {
            money.waiting.push(Waiting {
                amount: one.least.clone(),
                gross: Some(one.gross.clone()),
                on_whom: on_whom(project, &all, id, now),
                reason: "bought",
                project_id: project.id.clone(),
                project: project.name.clone(),
                lot: id,
                until: Some(one.valid_until),
            });
        }
    }
    for stored in entries {
        let entry = &stored.entry;
        let payment = Payment::of(entry);
        for &lot in mine.iter().chain(&bought) {
            let own = mine.contains(&lot);
            let received = match entry.kind.as_str() {
                "chain_paid" => payment
                    .as_ref()
                    .and_then(|p| p.line(lot))
                    // The payee's own part, or what the payer had bought of it.
                    .map(|l| if own { (l.payee_part(), !l.delivered) } else { (l.bought, false) }),
                "paid_early" if own && entry.lot == lot => Some((entry.amount(2), false)),
                "invoice_paid" if own && entry.lot == lot => Some((entry.amount(1), false)),
                "released" if own && entry.lot == lot => Some((entry.amount(0), false)),
                _ => None,
            };
            if let Some((value, waiting)) = received.filter(|(value, _)| *value > 0) {
                money.received.push(Received {
                    at: entry.at,
                    amount: value.to_string(),
                    project_id: project.id.clone(),
                    project: project.name.clone(),
                    lot,
                    seq: entry.seq,
                    waiting,
                });
            }
        }
    }
}

/// Nearest date first, newest receipt first.
pub fn sort(money: &mut Money) {
    money.dated.sort_by_key(|d| (d.at, d.lot));
    money.waiting.sort_by_key(|w| (w.until.unwrap_or(u64::MAX), w.lot));
    money.received.sort_by(|a, b| (b.at, b.seq).cmp(&(a.at, a.seq)));
    money.received.truncate(20);
}
