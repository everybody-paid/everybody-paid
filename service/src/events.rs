//! What happened, written in the same transaction as the thing that happened. One job turns events into
//! mail (`notify.rs`). The key makes every event happen once, also after a restart or a second reading.

use rusqlite::{params, Connection, Result};
use serde_json::{json, Value};

use crate::record::Entry;

pub fn add(
    db: &Connection,
    key: &str,
    kind: &str,
    project: Option<&str>,
    lot: u32,
    data: &Value,
    at: u64,
) -> Result<bool> {
    let added = db.execute(
        "INSERT OR IGNORE INTO events (key, kind, project, lot, data, at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![key, kind, project, lot, data.to_string(), at as i64],
    )?;
    Ok(added == 1)
}

/// The event of one entry of a site's record.
pub fn from_entry(db: &Connection, site: &str, entry: &Entry) -> Result<()> {
    let amounts: Vec<String> = entry.amounts.iter().map(i128::to_string).collect();
    let data = json!({"site": site, "by": entry.by, "amounts": amounts, "seq": entry.seq, "at": entry.at});
    add(db, &format!("entry:{site}:{}", entry.seq), &entry.kind, None, entry.lot, &data, entry.at)?;
    Ok(())
}
