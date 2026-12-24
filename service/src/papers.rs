//! The documents: certificate of completion, statement of account, payment advice and claim record.

use anyhow::{bail, Context, Result};
use serde_json::Value;

use crate::{
    calendar,
    payment::Payment,
    pdf::{Pdf, Style},
    store::Stored,
    text::{date, money, sentence},
    totals::Totals,
};

/// What the service adds to the chain's data: the project's name, the companies' names, and which
/// contracts the reader may see.
pub struct View<'a> {
    pub title: &'a str,
    pub names: &'a dyn Fn(&str) -> Option<String>,
    pub only: &'a dyn Fn(u32) -> bool,
}

impl View<'_> {
    fn name(&self, account: &Value) -> String {
        let address = account.as_str().unwrap_or_default();
        (self.names)(address).unwrap_or_else(|| address.to_string())
    }
}

fn head(pdf: &mut Pdf, title: &str, snapshot: &Value, view: &View) -> Result<()> {
    pdf.text(Style::Text, 9.0, "Everybody Paid")?;
    pdf.text(Style::Bold, 18.0, title)?;
    pdf.text(Style::Bold, 12.0, view.title)?;
    let site = snapshot["site"].as_str().unwrap_or_default();
    pdf.text(Style::Text, 8.0, &format!("Site {site}"))?;
    pdf.text(Style::Text, 8.0, "Amounts in test USDC. Stellar test network: test money, no legal effect.")?;
    pdf.gap();
    Ok(())
}

fn lot_of(snapshot: &Value, id: u32) -> Result<&Value> {
    snapshot["lots"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|lot| lot["id"].as_u64() == Some(u64::from(id)))
        .context("no such contract")
}

fn parties(pdf: &mut Pdf, lot: &Value, view: &View) -> Result<()> {
    let t = &lot["terms"];
    let label = t["label"].as_str().unwrap_or_default();
    pdf.text(Style::Bold, 11.0, &format!("Contract {}: {label}", lot["id"]))?;
    for (role, account) in [("Payer", &lot["payer"]), ("Payee", &t["payee"]), ("Certifier", &t["certifier"])]
    {
        pdf.text(Style::Text, 9.0, &format!("{role}: {}", view.name(account)))?;
    }
    Ok(())
}

fn footer(pdf: &mut Pdf, snapshot: &Value) -> Result<()> {
    let tip = snapshot["state"]["tip"].as_str().unwrap_or_default();
    let count = snapshot["state"]["seq"].as_u64().unwrap_or(0);
    pdf.gap();
    pdf.text(Style::Text, 8.0, &format!("Record: {count} entries, hash {tip}"))?;
    let note = if snapshot["complete"] == Value::Bool(true) {
        "The hash is the one the contract kept when this was written. Check the statement file with it."
    } else {
        "WARNING: entries are missing from this service. The sums are from the contract, the list is partial."
    };
    pdf.text(Style::Text, 8.0, note)
}

pub fn certificate(snapshot: &Value, entries: &[Stored], seq: u32, view: &View) -> Result<Pdf> {
    let stored = entries.iter().find(|s| s.entry.seq == seq).context("no such entry")?;
    let e = &stored.entry;
    let how = match e.kind.as_str() {
        "certified" => format!("Certified by {}", view.name(&Value::from(e.by.as_str()))),
        "certified_by_silence" => "Counts as given: the certifier did not answer in time".into(),
        "completed_by_date" => "Counts from the longstop date".into(),
        other => bail!("entry {seq} ({other}) is not a certificate"),
    };
    let (effective, amount) = match e.kind.as_str() {
        "certified" => (e.at, e.amount(0)),
        _ => (e.amount(0) as u64, e.amount(1)),
    };
    let mut pdf = Pdf::default();
    head(&mut pdf, "Certificate of completion", snapshot, view)?;
    parties(&mut pdf, lot_of(snapshot, e.lot)?, view)?;
    pdf.gap();
    pdf.text(Style::Bold, 11.0, &format!("Completed on {}", date(effective)))?;
    pdf.text(Style::Text, 10.0, &how)?;
    pdf.row(Style::Bold, 11.0, "Due at completion", &money(amount))?;
    pdf.text(Style::Text, 8.0, &format!("Entry {seq} of the record, written {}. Transaction", date(e.at)))?;
    pdf.text(Style::Text, 8.0, &stored.tx)?;
    footer(&mut pdf, snapshot)?;
    Ok(pdf)
}

fn line(pdf: &mut Pdf, stored: &Stored) -> Result<()> {
    let e = &stored.entry;
    let text = format!("{}  {}  contract {}  {}", e.seq, date(e.at), e.lot, sentence(e));
    pdf.text(Style::Text, 8.0, &text)
}

/// A payment reaches many contracts. Who does not see them all reads only his own part of it.
fn seen_line(pdf: &mut Pdf, stored: &Stored, only: &dyn Fn(u32) -> bool) -> Result<()> {
    let e = &stored.entry;
    let Some(payment) = Payment::of(e) else {
        return if e.lot == 0 || only(e.lot) { line(pdf, stored) } else { Ok(()) };
    };
    if payment.lines.iter().all(|l| only(l.lot)) {
        return line(pdf, stored);
    }
    for part in payment.lines.iter().filter(|l| only(l.lot)) {
        let waiting = if part.delivered { "" } else { " (waiting for a receiver)" };
        let text = format!(
            "{}  {}  contract {}  Paid {}{waiting}, {} kept back",
            e.seq,
            date(e.at),
            part.lot,
            money(part.cash),
            money(part.holdback)
        );
        pdf.text(Style::Text, 8.0, &text)?;
    }
    Ok(())
}

pub fn statement(snapshot: &Value, entries: &[Stored], view: &View) -> Result<Pdf> {
    let mut pdf = Pdf::default();
    head(&mut pdf, "Statement of account", snapshot, view)?;
    let all: Vec<_> = entries.iter().map(|s| s.entry.clone()).collect();
    let totals = Totals::of(&all);
    let events = calendar::of(snapshot);
    for lot in snapshot["lots"].as_array().into_iter().flatten() {
        let id = lot["id"].as_u64().unwrap_or(0) as u32;
        if !(view.only)(id) {
            continue;
        }
        parties(&mut pdf, lot, view)?;
        let t = totals.lots.get(&id).cloned().unwrap_or_default();
        let chain = |name: &str| lot[name].as_str().and_then(|s| s.parse().ok()).unwrap_or(0i128);
        for (name, amount) in [
            ("Invoiced", t.invoiced),
            ("Paid directly", t.paid_direct),
            ("Set aside from above", t.from_above),
            ("Paid into the account", t.paid_in),
            ("Passed down below", chain("passed_down")),
            ("Held", chain("held")),
            ("Reserved for claims", chain("reserved")),
            ("Due, not yet sent", chain("due")),
            ("Released", t.released),
            ("Awarded on claims", t.awarded),
            ("Given up", t.refunded),
        ] {
            pdf.row(Style::Text, 9.0, name, &money(amount))?;
        }
        for event in events.iter().filter(|event| event.lot == id) {
            pdf.text(Style::Text, 8.0, &format!("{}: {}", date(event.at), event.text))?;
        }
        pdf.gap();
    }
    pdf.text(Style::Bold, 11.0, "Every entry")?;
    for stored in entries {
        seen_line(&mut pdf, stored, view.only)?;
    }
    footer(&mut pdf, snapshot)?;
    Ok(pdf)
}

/// Progress by trade as it was signed with an application: the contract's number, trade, percent, amount.
pub struct Trade {
    pub lot: u32,
    pub trade: String,
    pub percent: f64,
    pub amount: i128,
}

/// What one payment brought to whom: the paper every company files.
pub fn payment(snapshot: &Value, stored: &Stored, trades: &[Trade], view: &View) -> Result<Pdf> {
    let e = &stored.entry;
    let paid = Payment::of(e).context("that entry is not a payment to the chain")?;
    let mut pdf = Pdf::default();
    head(&mut pdf, "Payment advice", snapshot, view)?;
    pdf.text(Style::Bold, 11.0, &format!("Paid on {}", date(e.at)))?;
    pdf.text(Style::Text, 9.0, &format!("Signed once by {}", view.name(&Value::from(e.by.as_str()))))?;
    if (view.only)(e.lot) {
        let companies = paid.lines.len();
        let noun = if companies == 1 { "company" } else { "companies" };
        pdf.row(Style::Bold, 12.0, &format!("One payment to {companies} {noun}"), &money(paid.total))?;
    }
    pdf.gap();
    for part in paid.lines.iter().filter(|l| (view.only)(l.lot)) {
        let lot = lot_of(snapshot, part.lot)?;
        let label = lot["terms"]["label"].as_str().unwrap_or_default();
        pdf.text(Style::Bold, 11.0, &view.name(&lot["terms"]["payee"]))?;
        pdf.text(Style::Text, 9.0, &format!("Contract {}: {label}", part.lot))?;
        for trade in trades.iter().filter(|t| t.lot == part.lot) {
            let what = format!("{}, {} % done", trade.trade, trade.percent);
            pdf.row(Style::Text, 8.0, &what, &money(trade.amount))?;
        }
        pdf.row(Style::Text, 9.0, "Applied for, shares below included", &money(part.gross))?;
        pdf.row(Style::Text, 9.0, "Kept back in the holdback account", &money(part.holdback))?;
        if part.from_above > 0 {
            pdf.row(Style::Text, 9.0, "of it out of the contract above", &money(part.from_above))?;
        }
        if part.bought > 0 {
            pdf.row(Style::Bold, 10.0, "To the company that had paid this invoice early", &money(part.bought))?;
        }
        if part.payee_part() > 0 {
            let how = if part.delivered { "Received" } else { "Waiting in the account for a receiver" };
            pdf.row(Style::Bold, 10.0, how, &money(part.payee_part()))?;
        }
        pdf.gap();
    }
    pdf.text(Style::Text, 8.0, &format!("Entry {} of the record. Transaction", e.seq))?;
    pdf.text(Style::Text, 8.0, &stored.tx)?;
    footer(&mut pdf, snapshot)?;
    Ok(pdf)
}

/// Everything that was signed about one claim, with the words behind each signature.
pub fn claim(
    snapshot: &Value,
    entries: &[Stored],
    case: u32,
    notes: &[(String, String)],
    view: &View,
) -> Result<Pdf> {
    const KINDS: [&str; 8] = [
        "claimed",
        "answered",
        "claim_withdrawn",
        "claim_decided",
        "claim_to_adjudicator",
        "claim_lapsed",
        "rejection_contested",
        "completion_decided",
    ];
    let of_case: Vec<&Stored> = entries
        .iter()
        .filter(|s| KINDS.contains(&s.entry.kind.as_str()) && s.entry.amount(0) == i128::from(case))
        .collect();
    let lot = of_case.first().context("no such claim")?.entry.lot;
    let mut pdf = Pdf::default();
    head(&mut pdf, &format!("Record of claim {case}"), snapshot, view)?;
    parties(&mut pdf, lot_of(snapshot, lot)?, view)?;
    pdf.gap();
    for stored in of_case {
        line(&mut pdf, stored)?;
        let by = view.name(&Value::from(stored.entry.by.as_str()));
        pdf.text(Style::Text, 8.0, &format!("Signed by {by}. Transaction {}", stored.tx))?;
        if let Some((_, note)) = notes.iter().find(|(doc, note)| *doc == stored.entry.doc && !note.is_empty())
        {
            pdf.text(Style::Text, 10.0, note)?;
        }
        pdf.gap();
    }
    footer(&mut pdf, snapshot)?;
    Ok(pdf)
}
