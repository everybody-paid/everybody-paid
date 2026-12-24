//! What happens by itself, on which day, and who can still act. The same list feeds the calendar page,
//! the calendar file and the reminders.

use serde::Serialize;
use serde_json::Value;

use crate::{
    application,
    text::{money, stamp},
};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Event {
    #[serde(serialize_with = "as_text")]
    pub at: u64,
    pub lot: u32,
    pub what: &'static str,
    pub amount: String,
    pub text: String,
    pub can_act: Vec<&'static str>,
}

fn as_text<S: serde::Serializer>(n: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&n.to_string())
}

fn number<T: std::str::FromStr + Default>(value: &Value) -> T {
    match value {
        Value::String(s) => s.parse().unwrap_or_default(),
        other => other.to_string().parse().unwrap_or_default(),
    }
}

/// The last day of an application. Passing it changes nothing on the chain.
pub const APPLICATION_ENDS: &str = "application_runs_out";

// Status numbers of the contract's types.rs.
const OPEN: u64 = 1;
const APPLIED: u64 = 2;
const DEFECTS: u64 = 3;
const WAITING: u64 = 0;
const CONTESTED: u64 = 1;

fn event(at: u64, lot: u32, what: &'static str, amount: i128, text: String, who: &[&'static str]) -> Event {
    Event { at, lot, what, amount: amount.to_string(), text, can_act: who.to_vec() }
}

/// All coming events of a site, earliest first.
pub fn of(snapshot: &Value) -> Vec<Event> {
    let periods = &snapshot["terms"]["periods"];
    let certify: u64 = number(&periods["certify"]);
    let answer: u64 = number(&periods["answer"]);
    let decide: u64 = number(&periods["decide"]);
    let judges = snapshot["terms"]["adjudicators"].as_array().map_or(0, Vec::len) as u64;
    let mut events = Vec::new();

    for lot in snapshot["lots"].as_array().into_iter().flatten() {
        let id: u32 = number(&lot["id"]);
        let status: u64 = number(&lot["status"]);
        let held: i128 = number(&lot["held"]);
        let due: i128 = number(&lot["due"]);
        let first = held * number::<i128>(&lot["terms"]["first_bps"]) / 10_000;
        let long_stop: u64 = number(&lot["terms"]["long_stop"]);
        let defects: u64 = number(&lot["terms"]["defects"]);
        let defects_end: u64 = number(&lot["defects_end"]);

        if due > 0 {
            let text = format!("{} is due and can be sent", money(due));
            events.push(event(number(&lot["completed_at"]), id, "release", due, text, &["anybody"]));
        }
        if status == APPLIED {
            let at = number::<u64>(&lot["applied_at"]) + certify;
            if at <= long_stop {
                let text = format!("If the certifier does not answer, {} is released", money(first));
                events.push(event(at, id, "certified_by_silence", first, text, &["certifier"]));
            }
        }
        if status == OPEN || status == APPLIED {
            let text = format!("Longstop: completion counts from today, {} is released", money(first));
            events.push(event(long_stop, id, "completed_by_date", first, text, &["certifier", "payee"]));
        }
        if status == DEFECTS && held > 0 {
            let text = format!("Defects period ends: last day to claim; then {} is released", money(held));
            events.push(event(defects_end, id, "defects_over", held, text, &["client", "payer"]));
        }
        if status == OPEN || status == APPLIED || status == DEFECTS {
            let completed: u64 = number(&lot["completed_at"]);
            let start = if completed > 0 { completed } else { long_stop };
            let at = start + defects + answer + decide * judges;
            let text = "Last day: after it everything held in this contract is due".to_string();
            events.push(event(at, id, "last_day", held, text, &[]));
        }
    }
    for case in snapshot["cases"].as_array().into_iter().flatten() {
        let status: u64 = number(&case["status"]);
        let lot: u32 = number(&case["lot"]);
        let id: u32 = number(&case["id"]);
        let amount: i128 = number(&case["amount"]);
        if status == WAITING {
            let at = number::<u64>(&case["opened_at"]) + answer;
            let text = format!("Claim {id} over {}: unanswered, it goes to the adjudicator", money(amount));
            events.push(event(at, lot, "claim_to_adjudicator", amount, text, &["payee"]));
        } else if status == CONTESTED {
            let contested: u64 = number(&case["contested_at"]);
            for turn in 1..=judges {
                let text = if turn < judges {
                    format!("Case {id}: the next adjudicator takes over")
                } else {
                    format!("Case {id} lapses without a decision, {} is free again", money(amount))
                };
                let what = if turn < judges { "next_adjudicator" } else { "claim_lapsed" };
                events.push(event(contested + decide * turn, lot, what, amount, text, &["adjudicator"]));
            }
        }
    }
    for proposal in snapshot["proposals"].as_array().into_iter().flatten() {
        let kind = proposal["change"][0].as_str().unwrap_or_default();
        if number::<u64>(&proposal["status"]) == 0 && (kind == "Payee" || kind == "Client") {
            let at = number::<u64>(&proposal["proposed_at"]) + number::<u64>(&periods["object"]);
            let id: u32 = number(&proposal["id"]);
            let text = format!("Change {id} of an address: last day to object");
            let lot = if kind == "Payee" { number(&proposal["change"][1]) } else { 0 };
            events.push(event(at, lot, "objection_ends", 0, text, &["old_address"]));
        }
    }
    for one in application::of(snapshot).into_iter().filter(|a| a.state == "waiting") {
        let text = format!(
            "Application for {} runs out: then nothing is paid and nothing is taken",
            money(one.gross())
        );
        events.push(event(one.valid_until, one.lot, APPLICATION_ENDS, one.gross(), text, &["payer"]));
    }
    events.sort_by_key(|e| (e.at, e.lot));
    events
}

/// Events from `now` on within `window` seconds, and whatever can be done at once.
pub fn within(events: &[Event], now: u64, window: u64) -> Vec<Event> {
    let fits = |e: &&Event| e.what == "release" || (e.at >= now && e.at <= now.saturating_add(window));
    events.iter().filter(fits).cloned().collect()
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(['\r', '\n'], " ")
}

/// Lines of a calendar file are at most 75 bytes; longer ones continue after a space.
fn fold(line: &str, out: &mut String) {
    let mut length = 0;
    for c in line.chars() {
        if length + c.len_utf8() > 74 {
            out.push_str("\r\n ");
            length = 1;
        }
        out.push(c);
        length += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// A calendar file with a reminder a week and a day before each date (RFC 5545).
pub fn ics(site: &str, title: &str, events: &[Event], now: u64) -> String {
    let mut out = String::new();
    let mut line = |text: &str| fold(text, &mut out);
    line("BEGIN:VCALENDAR");
    line("VERSION:2.0");
    line("PRODID:-//Everybody Paid//EN");
    for e in events.iter().filter(|e| e.what != "release") {
        line("BEGIN:VEVENT");
        line(&format!("UID:{site}-{}-{}-{}@holdback", e.lot, e.what, e.at));
        line(&format!("DTSTAMP:{}", stamp(now)));
        line(&format!("DTSTART:{}", stamp(e.at)));
        line(&format!("SUMMARY:{}", escape(&format!("{title}, contract {}: {}", e.lot, e.text))));
        line(&format!("DESCRIPTION:{}", escape(&format!("Site {site}. Can act: {}", e.can_act.join(" ")))));
        for trigger in ["-P7D", "-P1D"] {
            line("BEGIN:VALARM");
            line("ACTION:DISPLAY");
            line(&format!("DESCRIPTION:{}", escape(&e.text)));
            line(&format!("TRIGGER:{trigger}"));
            line("END:VALARM");
        }
        line("END:VEVENT");
    }
    line("END:VCALENDAR");
    out
}
