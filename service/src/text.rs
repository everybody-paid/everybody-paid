//! Sentences in the words of the trade, and the way amounts and dates are written.

use crate::{config::DECIMALS, payment::Payment, record::Entry};

/// `10000000000` becomes `1,000.00`. Nothing is rounded: smaller parts are shown if there are any.
pub fn money(amount: i128) -> String {
    let unit = 10_u128.pow(DECIMALS);
    let magnitude = amount.unsigned_abs();
    let whole = (magnitude / unit).to_string();
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let mut fraction = format!("{:07}", magnitude % unit);
    while fraction.len() > 2 && fraction.ends_with('0') {
        fraction.pop();
    }
    let sign = if amount < 0 { "-" } else { "" };
    format!("{sign}{grouped}.{fraction}")
}

/// Year, month, day of a day number counted from 1 January 1970 (Howard Hinnant's method).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn parts(seconds: u64) -> (i64, u32, u32, u64, u64, u64) {
    let (year, month, day) = civil((seconds / 86_400) as i64);
    let rest = seconds % 86_400;
    (year, month, day, rest / 3600, rest / 60 % 60, rest % 60)
}

/// `2026-12-23 14:32:10 UTC`
pub fn date(seconds: u64) -> String {
    let (y, mo, d, h, mi, s) = parts(seconds);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
}

/// `20261223T143210Z`, as calendar files want it.
pub fn stamp(seconds: u64) -> String {
    let (y, mo, d, h, mi, s) = parts(seconds);
    format!("{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}Z")
}

pub fn contract_error(number: u32) -> String {
    let name = match number {
        70 => "there is no application waiting",
        71 => "the application has changed, look again",
        72 => "the shares below are more than the sum asked for",
        73 => "somebody would get less than he signed for",
        74 => "an application below is neither included nor left out",
        75 => "this contract is part of an application above, it is paid from there",
        76 => "one payment reaches 32 companies at most",
        77 => "this application was paid early and cannot ask for less",
        1 => "the terms of the site are not sound",
        2 => "the terms of the contract are not sound",
        3 => "the amount is not allowed",
        4 => "the amount is too small to hold anything back",
        5 => "one party cannot have two of these roles",
        10 => "there is no such contract on this site",
        11 => "there is no such claim",
        12 => "there is no such change",
        20 => "this person is not a party to it",
        30 => "not possible in this state",
        31 => "too early",
        32 => "too late",
        33 => "nothing is due",
        40 => "wrong invoice number",
        41 => "more than is held",
        42 => "the certifier is not the same as above",
        50 => "too many contracts on this site",
        51 => "too many levels of subcontractors",
        52 => "a claim is already open",
        60 => "the yield vault is not built",
        61 => "the yield vault does not answer",
        _ => return format!("error {number}"),
    };
    format!("{name} (error {number})")
}

/// What one line of the record says.
pub fn sentence(e: &Entry) -> String {
    let a = |i| money(e.amount(i));
    let percent = |i| format!("{}", e.amount(i) as f64 / 100.0);
    match e.kind.as_str() {
        "opened" => "The site was opened".into(),
        "lot_offered" => format!(
            "Contract offered: {} % held back, {} % of it released at completion",
            percent(0),
            percent(1)
        ),
        "offer_withdrawn" => "The offer was withdrawn".into(),
        "lot_accepted" => "The contract was accepted".into(),
        "lot_approved" => format!("The client approved up to {} out of the money above", a(0)),
        "invoice_paid" => {
            format!(
            "Invoice {}: {}, of which {} paid out and {} set aside ({} out of the account above, {} paid in)",
            e.amount(5), a(0), a(1), a(2), a(3), a(4)
        )
        }
        "completion_applied" => format!(
            "Reported finished. Without an answer the certificate counts as given on {}",
            date(e.amount(0) as u64)
        ),
        "certified" => format!("Completion certified, {} becomes due", a(0)),
        "certified_by_silence" => format!(
            "No answer from the certifier: the certificate counts as given on {}, {} becomes due",
            date(e.amount(0) as u64),
            a(1)
        ),
        "completed_by_date" => format!(
            "The longstop date passed: completion counts from {}, {} becomes due",
            date(e.amount(0) as u64),
            a(1)
        ),
        "rejected" => "Completion was rejected".into(),
        "rejection_contested" => format!("The rejection was contested (case {})", e.amount(0)),
        "completion_decided" if e.amount(1) == 1 => {
            format!("Case {}: the adjudicator decided that the work is complete", e.amount(0))
        }
        "completion_decided" => {
            format!("Case {}: the adjudicator decided that the work is not complete", e.amount(0))
        }
        "claimed" => format!("Claim {} over {}", e.amount(0), a(1)),
        "answered" => format!("Claim {}: {} accepted, {} contested", e.amount(0), a(1), a(2)),
        "claim_withdrawn" => format!("Claim {} withdrawn, {} free again", e.amount(0), a(1)),
        "claim_decided" => format!("Claim {} decided: {} awarded, {} free again", e.amount(0), a(1), a(2)),
        "claim_to_adjudicator" => {
            format!("Claim {} was not answered in time and went to the adjudicator", e.amount(0))
        }
        "claim_lapsed" => {
            format!("Claim {} lapsed: no adjudicator decided, {} free again", e.amount(0), a(1))
        }
        "released" => format!("{} paid out", a(0)),
        "refunded" => format!("The payee gave up {}", a(0)),
        "sent_back" => format!("{} went back into the account above, {} to the claimant", a(0), a(1)),
        "payout_changed" => "The payee named another receiving address".into(),
        "payout_failed" => format!("{} could not be delivered and stays due", a(0)),
        "defects_over" => format!("The defects period ended, {} becomes due", a(0)),
        "closed" => "The contract is closed".into(),
        "change_proposed" => format!("Change {} proposed", e.amount(0)),
        "change_agreed" => format!("Change {} agreed", e.amount(0)),
        "change_objected" => format!("Change {} objected to", e.amount(0)),
        "change_done" => format!("Change {} carried out", e.amount(0)),
        "applied" => format!(
            "Application {}: {} asked for, at least {} to be received now, {} companies",
            e.amount(0),
            a(1),
            a(2),
            e.amount(3)
        ),
        "application_withdrawn" => "The application was withdrawn".into(),
        "application_returned" => "The application was sent back".into(),
        "chain_paid" => match Payment::of(e) {
            Some(p) => {
                let waiting = match p.waiting() {
                    0 => String::new(),
                    w => format!("; {} wait for a receiver who could not be paid", money(w)),
                };
                format!(
                    "Paid {} with one signature to {} {}, {} kept back{waiting}",
                    money(p.total),
                    p.lines.len(),
                    if p.lines.len() == 1 { "company" } else { "companies" },
                    money(p.kept())
                )
            }
            None => "A payment to the chain".into(),
        },
        "paid_early" => {
            format!("Application {} paid early: {} now, {} fee", e.amount(0), a(2), a(3))
        }
        other => other.replace('_', " "),
    }
}
