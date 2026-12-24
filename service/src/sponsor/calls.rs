//! Every sponsored call, written before it is sent and settled afterwards. A closed browser or a restart
//! loses nothing, and the limits survive both.

use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use stellar_xdr::{HostFunction, ScVal};

use super::denied;
use crate::{rpc::Rpc, scval, store::Store};

/// How long a sponsored transaction may still enter the ledger.
pub const LIFE: u64 = 300;
pub const PER_DAY_USER: u32 = 300;
pub const PER_DAY_ADDRESS: u32 = 300;
pub const PER_DAY_COMPANY: u32 = 600;
/// Fees one person and one company may cause in a day, in stroops: 15 and 30 XLM.
pub const FEES_DAY_USER: i64 = 150_000_000;
pub const FEES_DAY_COMPANY: i64 = 300_000_000;

/// Refuses a call whose fee would take a person or a company over the day's share of the fee account.
pub fn within_fees(store: &Store, user: &str, company: &str, fee: i64, now: u64) -> Result<()> {
    let db = store.db.lock();
    let since = now.saturating_sub(86_400) as i64;
    for (column, value, most) in [("user", user, FEES_DAY_USER), ("company", company, FEES_DAY_COMPANY)] {
        // Without a person it is our own upkeep and the front page.
        if value.is_empty() || user.is_empty() {
            continue;
        }
        let sql = format!("SELECT COALESCE(SUM(fee),0) FROM submissions WHERE {column}=?1 AND at>?2");
        let spent: i64 = db.query_row(&sql, params![value, since], |r| r.get(0))?;
        if spent.saturating_add(fee) > most {
            return Err(denied("RATE_LIMITED", "the day's share of paid fees is used up"));
        }
    }
    Ok(())
}

/// Refuses over the day's limits and returns the company behind the signing account, if any.
pub fn within_limits(store: &Store, user: &str, address: &str, now: u64) -> Result<String> {
    let db = store.db.lock();
    let company: String = db
        .query_row("SELECT id FROM companies WHERE account=?1", [address], |r| r.get(0))
        .optional()?
        .unwrap_or_default();
    let since = now.saturating_sub(86_400) as i64;
    for (column, value, most) in [
        ("user", user, PER_DAY_USER),
        ("address", address, PER_DAY_ADDRESS),
        ("company", company.as_str(), PER_DAY_COMPANY),
    ] {
        if value.is_empty() {
            continue;
        }
        let sql = format!("SELECT COUNT(*) FROM submissions WHERE {column}=?1 AND at>?2");
        let count: u32 = db.query_row(&sql, params![value, since], |r| r.get(0))?;
        if count >= most {
            return Err(denied("RATE_LIMITED", "the day's limit of paid calls is reached"));
        }
    }
    Ok(company)
}

#[derive(Debug, Default)]
pub struct Call {
    pub site: String,
    pub function: String,
    pub lot: u32,
}

/// Which site and contract a call is about.
pub fn describe(store: &Store, function: &HostFunction) -> Call {
    let HostFunction::InvokeContract(call) = function else {
        return Call { function: "create_account".into(), ..Call::default() };
    };
    let mut out = Call {
        site: call.contract_address.to_string(),
        function: String::from_utf8_lossy(call.function_name.0.as_slice()).into_owned(),
        lot: 0,
    };
    let first = call.args.first().and_then(|a| match a {
        ScVal::U32(n) => Some(*n),
        _ => None,
    });
    match out.function.as_str() {
        // The first argument is a case: look up which contract it is about.
        "answer" | "withdraw_claim" | "decide_claim" | "decide_completion" => {
            let snapshot = store.snapshot(&out.site).ok().flatten().unwrap_or(Value::Null);
            out.lot = snapshot["cases"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["id"].as_u64() == first.map(u64::from))
                .and_then(|c| c["lot"].as_u64())
                .map_or(0, |l| l as u32);
        }
        "agree" | "object" | "execute" | "propose" | "remove_context_rule" => {}
        _ => out.lot = first.unwrap_or(0),
    }
    if out.function == "open" || out.function == "transfer" {
        // Not calls on a site.
        out.site = call
            .args
            .first()
            .and_then(|a| scval::plain(a).ok())
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default();
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn write(
    store: &Store,
    hash: &str,
    user: &str,
    company: &str,
    address: &str,
    call: &Call,
    fee: i64,
    at: u64,
    expires: u64,
) -> Result<()> {
    store.db.lock().execute(
        "INSERT OR REPLACE INTO submissions (hash,user,company,address,site,fn,lot,state,fee,at,expires)
         VALUES (?1,?2,?3,?4,?5,?6,?7,'sent',?8,?9,?10)",
        params![
            hash,
            user,
            company,
            address,
            call.site,
            call.function,
            call.lot,
            fee,
            at as i64,
            expires as i64
        ],
    )?;
    Ok(())
}

pub fn settle(store: &Store, hash: &str, success: bool) -> Result<()> {
    let (state, error) = if success { ("done", "") } else { ("failed", "the network refused it") };
    store
        .db
        .lock()
        .execute("UPDATE submissions SET state=?2, error=?3 WHERE hash=?1", params![hash, state, error])?;
    Ok(())
}

/// Whether the same upkeep is still on its way.
pub fn pending(store: &Store, site: &str, function: &str, lot: u32) -> Result<bool> {
    Ok(store.db.lock().query_row(
        "SELECT EXISTS(SELECT 1 FROM submissions WHERE site=?1 AND state='sent' AND fn=?2 AND lot=?3)",
        params![site, function, lot],
        |r| r.get(0),
    )?)
}

/// Settles calls whose answer we never got, for example because the service stopped while sending.
pub async fn settle_open(store: &Store, rpc: &Rpc, now: u64) -> Result<u32> {
    let open: Vec<(String, u64)> = {
        let db = store.db.lock();
        let mut query = db.prepare("SELECT hash, expires FROM submissions WHERE state='sent' LIMIT 50")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut settled = 0;
    for (hash, expires) in open {
        let result = rpc.call("getTransaction", json!({"hash": hash})).await?;
        match result["status"].as_str() {
            Some("SUCCESS") => settle(store, &hash, true)?,
            Some("FAILED") => settle(store, &hash, false)?,
            // A minute of margin over the time bound, for clocks that differ.
            _ if now > expires + 60 => {
                store.db.lock().execute(
                    "UPDATE submissions SET state='failed', error='it never reached the ledger' WHERE hash=?1",
                    [&hash],
                )?;
            }
            _ => continue,
        }
        settled += 1;
    }
    Ok(settled)
}
