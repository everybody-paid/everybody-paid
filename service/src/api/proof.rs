//! The public page of one payment: the entry, the whole record it hangs in, the hash recomputed from it
//! and the hash the contract keeps. Addresses, amounts and the labels written on the chain; no names.

use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

use super::{
    error::{not_found, Answer, Result},
    public, Shared,
};
use crate::{
    config,
    payment::Payment,
    record::{self, Entry, Terms},
    store::Stored,
    text,
};

fn plain(entry: &Entry) -> Value {
    let amounts: Vec<String> = entry.amounts.iter().map(i128::to_string).collect();
    json!({
        "seq": entry.seq, "at": entry.at, "kind": entry.kind, "lot": entry.lot, "by": entry.by,
        "amounts": amounts, "doc": entry.doc,
    })
}

fn lot_of(snapshot: &Value, id: u32) -> Option<&Value> {
    snapshot["lots"].as_array()?.iter().find(|l| l["id"].as_u64() == Some(u64::from(id)))
}

fn breakdown(snapshot: &Value, payment: &Payment) -> Value {
    let lines: Vec<Value> = payment
        .lines
        .iter()
        .map(|line| {
            let lot = lot_of(snapshot, line.lot);
            json!({
                "lot": line.lot,
                "parentLot": lot.map(|l| &l["parent"]),
                "label": lot.map(|l| &l["terms"]["label"]),
                "payee": lot.map(|l| &l["terms"]["payee"]),
                "gross": line.gross.to_string(), "holdback": line.holdback.to_string(),
                "fromAbove": line.from_above.to_string(), "cash": line.cash.to_string(),
                "waiting": !line.delivered, "bought": line.bought.to_string(),
            })
        })
        .collect();
    json!({
        "number": payment.number, "total": payment.total.to_string(), "kept": payment.kept().to_string(),
        "waiting": payment.waiting().to_string(), "addsUp": payment.adds_up(), "companies": lines,
    })
}

fn page(app: &Shared, site: &str, snapshot: &Value, entries: &[Stored], seq: u32) -> Result<Value> {
    let found = entries
        .iter()
        .find(|s| s.entry.seq == seq)
        .ok_or_else(|| not_found("there is no such entry on this site"))?;
    let terms: Terms = serde_json::from_value(snapshot["terms"].clone())?;
    let record: Vec<Entry> = entries.iter().map(|s| s.entry.clone()).collect();
    // With a hole in the record there is no hash to compare, and the page says so.
    let recomputed = record::tip(site, &terms, &record).ok();
    let kept = snapshot["state"]["tip"].as_str();
    Ok(json!({
        "network": "testnet",
        "site": site,
        "title": terms.title,
        "seq": seq,
        "tx": found.tx,
        "explorer": {
            "tx": (!found.tx.is_empty()).then(|| format!("{}/tx/{}", config::EXPLORER, found.tx)),
            "contract": format!("{}/contract/{site}", config::EXPLORER),
        },
        "factory": app.config.factory,
        "entry": plain(&found.entry),
        "text": text::sentence(&found.entry),
        "payment": Payment::of(&found.entry).map(|p| breakdown(snapshot, &p)),
        "terms": snapshot["terms"],
        "entries": record.iter().map(plain).collect::<Vec<_>>(),
        "tip": recomputed,
        "contractTip": kept,
        "matches": recomputed.is_some() && recomputed.as_deref() == kept,
        "readAt": snapshot["readAt"],
    }))
}

pub async fn one(State(app): State<Shared>, Path((site, seq)): Path<(String, u32)>) -> Answer {
    let snapshot = public::snapshot(&app, &site).await?;
    let entries = app.store.entries(&site, 0)?;
    Ok(Json(page(&app, &site, &snapshot, &entries, seq)?))
}

/// The newest payment of a site: what the front page replays for the sample.
pub async fn newest(State(app): State<Shared>, Path(site): Path<String>) -> Answer {
    let snapshot = public::snapshot(&app, &site).await?;
    let entries = app.store.entries(&site, 0)?;
    let seq = entries
        .iter()
        .rev()
        .find(|s| s.entry.kind == "chain_paid")
        .map(|s| s.entry.seq)
        .ok_or_else(|| not_found("no payment to the chain has been made on this site"))?;
    Ok(Json(page(&app, &site, &snapshot, &entries, seq)?))
}
