//! Follows the contracts' events. The factory announces sites, every site announces its entries.
//! After reading, the stored record of a site is checked against the hash the contract keeps.

use std::collections::BTreeSet;

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::{
    application,
    chain::Chain,
    record::{self, Entry},
    scval,
    sponsor::now,
    store::{Store, Stored},
};

/// The symbols `opened` and `entry` as the first topic of an event.
const OPENED: &str = "AAAADwAAAAZvcGVuZWQAAA==";
const ENTRY: &str = "AAAADwAAAAVlbnRyeQAAAA==";

#[derive(Debug)]
pub enum Seen {
    Opened { site: String },
    Entry { site: String, stored: Stored },
}

/// One event of the RPC as ours, or `None` for anything else.
pub fn parse(event: &Value, factory: &str) -> Result<Option<Seen>> {
    if event["inSuccessfulContractCall"] == json!(false) {
        return Ok(None);
    }
    let Some(contract) = event["contractId"].as_str() else { return Ok(None) };
    let topics: Vec<&str> =
        event["topic"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    match topics.as_slice() {
        [OPENED, site] if contract == factory => {
            let site = scval::plain(&scval::from_base64(site)?)?;
            Ok(Some(Seen::Opened { site: site.as_str().context("no address")?.to_string() }))
        }
        // Anybody may publish an event that looks like ours, with any value in it. What does not
        // read as an entry is nobody's entry, and never stops the reading.
        [ENTRY, kind, lot] => Ok(entry(event, kind, lot).map(|stored| Seen::Entry {
            site: contract.to_string(),
            stored,
        })),
        _ => Ok(None),
    }
}

fn entry(event: &Value, kind: &str, lot: &str) -> Option<Stored> {
    let read = |text: &str| scval::from_base64(text).ok().and_then(|v| scval::plain(&v).ok());
    let mut data = read(event["value"].as_str()?)?;
    let object = data.as_object_mut()?;
    object.insert("kind".into(), read(kind)?);
    object.insert("lot".into(), read(lot)?);
    let entry = serde_json::from_value::<Entry>(data).ok()?;
    let tx = event["txHash"].as_str().unwrap_or_default().to_string();
    Some(Stored { entry, tx })
}

/// The ledger a paging cursor points into.
fn cursor_ledger(cursor: &str) -> u32 {
    cursor.split('-').next().and_then(|t| t.parse::<u64>().ok()).map_or(0, |toid| (toid >> 32) as u32)
}

/// Reads all new events. Returns the sites that changed.
pub async fn step(
    chain: &Chain,
    store: &Store,
    factory: &str,
    start_ledger: u32,
) -> Result<BTreeSet<String>> {
    let mut changed = BTreeSet::new();
    let filters = json!([
        {"type": "contract", "contractIds": [factory], "topics": [[OPENED, "*"]]},
        {"type": "contract", "topics": [[ENTRY, "*", "*"]]},
    ]);
    // A request scans a limited number of ledgers, so catching up takes several.
    for _ in 0..200 {
        let cursor = store.cursor()?;
        let mut params = json!({"filters": filters, "pagination": {"limit": 200}});
        match &cursor {
            Some(cursor) => params["pagination"]["cursor"] = json!(cursor),
            None => {
                let health = chain.rpc.call("getHealth", json!({})).await?;
                let oldest = health["oldestLedger"].as_u64().context("no oldest ledger")? as u32;
                params["startLedger"] = json!(start_ledger.max(oldest + 1));
            }
        }
        let page = match chain.rpc.call("getEvents", params).await {
            Ok(page) => page,
            Err(error) if cursor.is_some() && error.to_string().contains("ledger range") => {
                crate::log::problem("follower", "the reading position is older than the network remembers");
                store.set_meta("gap_since", &now().to_string())?;
                store.forget_cursor()?;
                continue;
            }
            Err(error) => return Err(error),
        };
        let mut sites = Vec::new();
        let mut entries = Vec::new();
        for event in page["events"].as_array().into_iter().flatten() {
            match parse(event, factory)? {
                Some(Seen::Opened { site }) => sites.push(site),
                Some(Seen::Entry { site, stored }) => entries.push((site, stored)),
                None => {}
            }
        }
        // Entries only count from addresses the factory knows.
        let mut known = BTreeSet::new();
        for site in entries.iter().map(|(site, _)| site).collect::<BTreeSet<_>>() {
            if sites.contains(site) || store.has_site(site)? || chain.is_site(factory, site).await? {
                known.insert(site.clone());
            }
        }
        entries.retain(|(site, _)| known.contains(site));
        let next = page["cursor"].as_str().context("no cursor")?.to_string();
        store.commit(&sites, &[], None)?;
        take(store, &entries)?;
        changed.extend(sites);
        changed.extend(entries.into_iter().map(|(site, _)| site));
        let latest = page["latestLedger"].as_u64().unwrap_or(0) as u32;
        let known: u32 = store.meta("latest_ledger")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        if latest > 0 && latest.saturating_add(1_000) < known {
            // The network started again from nothing: read from the beginning of what it remembers.
            crate::log::problem("follower", "the test network was reset");
            store.set_meta("reset_at", &now().to_string())?;
            store.set_meta("latest_ledger", &latest.to_string())?;
            store.forget_cursor()?;
            continue;
        }
        // Only now, with everything stored, does the reading position move.
        store.commit(&[], &[], Some(&next))?;
        store.set_meta("latest_ledger", &latest.to_string())?;
        store.set_meta("read_ledger", &cursor_ledger(&next).min(latest).to_string())?;
        if cursor_ledger(&next) + 1 >= latest || Some(&next) == cursor.as_ref() {
            break;
        }
    }
    Ok(changed)
}

/// Stores the entries site by site. One that contradicts what is stored is put aside and reported; it
/// must not stop the others from being read.
fn take(store: &Store, entries: &[(String, Stored)]) -> Result<()> {
    if store.commit(&[], entries, None).is_ok() {
        return Ok(());
    }
    for one in entries {
        if let Err(error) = store.commit(&[], std::slice::from_ref(one), None) {
            if !error.to_string().contains("two different entries") {
                return Err(error);
            }
            crate::log::problem("follower", &error.to_string());
            store.note_conflict(&one.0, &one.1, now())?;
        }
    }
    Ok(())
}

/// How far behind the network the reading is, in ledgers.
pub fn lag(store: &Store) -> Result<u64> {
    let get = |name: &str| -> Result<u64> { Ok(store.meta(name)?.and_then(|v| v.parse().ok()).unwrap_or(0)) };
    Ok(get("latest_ledger")?.saturating_sub(get("read_ledger")?))
}

/// Whether the stored entries are all of them: recomputed, they give the hash in the contract.
pub fn is_complete(store: &Store, site: &str, snapshot: &Value) -> Result<bool> {
    let terms = serde_json::from_value(snapshot["terms"].clone())?;
    let entries: Vec<Entry> = store.entries(site, 0)?.into_iter().map(|s| s.entry).collect();
    Ok(record::tip(site, &terms, &entries).is_ok_and(|tip| snapshot["state"]["tip"] == json!(tip)))
}

/// Reads the site from the chain, checks the record and stores both.
pub async fn refresh(chain: &Chain, store: &Store, site: &str) -> Result<Value> {
    let mut snapshot = chain.snapshot(site).await?;
    let complete = is_complete(store, site, &snapshot)?;
    let entries: Vec<Entry> = store.entries(site, 0)?.into_iter().map(|s| s.entry).collect();
    let applications = application::read(&chain.rpc, site, &snapshot, &entries).await?;
    store.note_applications(site, &applications, now())?;
    snapshot["applications"] = json!(applications);
    snapshot["complete"] = json!(complete);
    snapshot["readAt"] = json!(now());
    store.save_snapshot(site, &snapshot, complete)?;
    Ok(snapshot)
}

/// `refresh` for somebody who is waiting: after a few seconds the last view has to do.
pub async fn refresh_soon(chain: &Chain, store: &Store, site: &str) -> Result<Value> {
    tokio::time::timeout(std::time::Duration::from_secs(4), refresh(chain, store, site))
        .await
        .context("Stellar's test network does not answer in time")?
}

/// One full round: events, then the sites that changed or are not yet complete.
pub async fn round(chain: &Chain, store: &Store, factory: &str, start_ledger: u32) -> Result<usize> {
    let changed = step(chain, store, factory, start_ledger).await?;
    finish(chain, store, changed).await
}

/// The second half of a round, after whoever waits for news has had the entries.
pub async fn finish(chain: &Chain, store: &Store, mut stale: BTreeSet<String>) -> Result<usize> {
    stale.extend(store.sites()?.into_iter().filter(|s| s.snapshot.is_none()).map(|s| s.site));
    // One site that cannot be read must not leave the others stale.
    let mut failed = None;
    for site in &stale {
        if let Err(error) = refresh(chain, store, site).await {
            failed = Some(error.context(format!("site {site}")));
        }
    }
    match failed {
        Some(error) => Err(error),
        None => Ok(stale.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stranger_cannot_stop_the_reading() {
        // A number (u32 7) and an i64 where an entry has a map.
        for value in ["AAAAAwAAAAc=", "AAAABgAAAAAAAAAH", "not xdr"] {
            let event = json!({"contractId": "CX", "topic": [ENTRY, OPENED, "AAAAAwAAAAc="], "value": value});
            assert!(parse(&event, "CFACTORY").unwrap().is_none());
        }
        assert!(parse(&json!({"topic": [ENTRY]}), "CFACTORY").unwrap().is_none());
    }
}
