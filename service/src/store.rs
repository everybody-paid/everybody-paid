//! SQLite. The entries of a site are keyed by their number, and the reading position moves in the same
//! transaction as the entries: a restart neither loses nor counts anything twice.

use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::{application::Application, db::Db, events, record::Entry};

pub struct Store {
    pub db: Db,
}

/// An entry with the transaction that wrote it.
#[derive(Clone, Debug)]
pub struct Stored {
    pub entry: Entry,
    pub tx: String,
}

pub struct SiteRow {
    pub site: String,
    pub snapshot: Option<Value>,
    pub complete: bool,
}

impl Store {
    pub fn open(path: &str) -> Result<Self> {
        Ok(Store { db: Db::open(path)? })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock()
    }

    pub fn cursor(&self) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT value FROM meta WHERE name='cursor'", [], |r| r.get(0)).optional()?)
    }

    pub fn forget_cursor(&self) -> Result<()> {
        self.db().execute("DELETE FROM meta WHERE name='cursor'", [])?;
        Ok(())
    }

    /// New sites, new entries and the new reading position, all or nothing. An entry that is already
    /// there is skipped; one that differs from what is there is an error.
    pub fn commit(
        &self,
        sites: &[String],
        entries: &[(String, Stored)],
        cursor: Option<&str>,
    ) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut added = 0;
        for site in sites {
            tx.execute("INSERT OR IGNORE INTO sites (site) VALUES (?1)", [site])?;
        }
        for (site, stored) in entries {
            let body = serde_json::to_string(&stored.entry)?;
            let seq = stored.entry.seq;
            tx.execute("INSERT OR IGNORE INTO sites (site) VALUES (?1)", [site])?;
            let new = tx.execute(
                "INSERT OR IGNORE INTO entries (site, seq, body, tx) VALUES (?1, ?2, ?3, ?4)",
                params![site, seq, body, stored.tx],
            )?;
            if new == 0 {
                let known: String = tx.query_row(
                    "SELECT body FROM entries WHERE site=?1 AND seq=?2",
                    params![site, seq],
                    |r| r.get(0),
                )?;
                if known != body {
                    bail!("two different entries {seq} for {site}");
                }
            }
            if new == 1 {
                events::from_entry(&tx, site, &stored.entry)?;
            }
            added += new;
        }
        if let Some(cursor) = cursor {
            tx.execute("INSERT OR REPLACE INTO meta VALUES ('cursor', ?1)", [cursor])?;
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn entries(&self, site: &str, after: u32) -> Result<Vec<Stored>> {
        let db = self.db();
        let mut query = db.prepare("SELECT body, tx FROM entries WHERE site=?1 AND seq>?2 ORDER BY seq")?;
        let rows = query.query_map(params![site, after], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
        rows.map(|row| {
            let (body, tx) = row?;
            Ok(Stored { entry: serde_json::from_str(&body)?, tx })
        })
        .collect()
    }

    pub fn save_snapshot(&self, site: &str, snapshot: &Value, complete: bool) -> Result<()> {
        self.db().execute(
            "INSERT INTO sites (site, snapshot, complete) VALUES (?1, ?2, ?3)
             ON CONFLICT(site) DO UPDATE SET snapshot=?2, complete=?3",
            params![site, snapshot.to_string(), complete],
        )?;
        Ok(())
    }

    pub fn sites(&self) -> Result<Vec<SiteRow>> {
        let db = self.db();
        let mut query = db.prepare("SELECT site, snapshot, complete FROM sites ORDER BY site")?;
        let rows = query.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, bool>(2)?))
        })?;
        rows.map(|row| {
            let (site, snapshot, complete) = row?;
            let snapshot = snapshot.map(|s| serde_json::from_str(&s)).transpose()?;
            Ok(SiteRow { site, snapshot, complete })
        })
        .collect()
    }

    pub fn has_site(&self, site: &str) -> Result<bool> {
        let found: Option<i64> =
            self.db().query_row("SELECT 1 FROM sites WHERE site=?1", [site], |r| r.get(0)).optional()?;
        Ok(found.is_some())
    }

    /// Books `stroops` against the day's budget. `false` if they do not fit.
    pub fn spend(&self, day: u64, stroops: i64, limit: i64) -> Result<bool> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let so_far: i64 = tx
            .query_row("SELECT stroops FROM spent WHERE day=?1", [day as i64], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        if so_far.saturating_add(stroops) > limit {
            return Ok(false);
        }
        tx.execute("INSERT OR REPLACE INTO spent VALUES (?1, ?2)", params![day as i64, so_far + stroops])?;
        tx.commit()?;
        Ok(true)
    }

    pub fn meta(&self, name: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT value FROM meta WHERE name=?1", [name], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, name: &str, value: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO meta VALUES (?1, ?2)", params![name, value])?;
        Ok(())
    }

    /// An entry that differs from the stored one with the same number: kept aside, never silently taken.
    pub fn note_conflict(&self, site: &str, stored: &Stored, at: u64) -> Result<()> {
        self.db().execute(
            "INSERT OR IGNORE INTO conflicts VALUES (?1, ?2, ?3, ?4)",
            params![site, stored.entry.seq, serde_json::to_string(&stored.entry)?, at as i64],
        )?;
        Ok(())
    }

    /// Every application ever seen is kept: the ledger holds only the newest of a lot, and the paper of
    /// an old payment still wants the progress it was made for.
    pub fn note_applications(&self, site: &str, all: &[Application], at: u64) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for one in all {
            tx.execute(
                "INSERT INTO applications (site, lot, number, digest, state, json, at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(site, lot, number, digest) DO UPDATE SET state=?5, json=?6",
                params![
                    site,
                    one.lot,
                    one.number,
                    one.digest,
                    one.state,
                    serde_json::to_string(one)?,
                    at as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The document behind an application of which only the digest is left, for example after payment.
    pub fn application_doc(&self, site: &str, digest: &str) -> Result<Option<String>> {
        let text: Option<String> = self
            .db()
            .query_row(
                "SELECT json FROM applications WHERE site=?1 AND digest=?2",
                params![site, digest],
                |r| r.get(0),
            )
            .optional()?;
        Ok(text.and_then(|t| serde_json::from_str::<Application>(&t).ok()).map(|a| a.doc))
    }

    /// Whether an application on the chain was signed over this document.
    pub fn application_has_doc(&self, site: &str, doc: &str) -> Result<bool> {
        Ok(self.db().query_row(
            "SELECT EXISTS(SELECT 1 FROM applications WHERE site=?1 AND json_extract(json,'$.doc')=?2)",
            params![site, doc],
            |r| r.get(0),
        )?)
    }

    pub fn snapshot(&self, site: &str) -> Result<Option<Value>> {
        let text: Option<Option<String>> = self
            .db()
            .query_row("SELECT snapshot FROM sites WHERE site=?1", [site], |r| r.get(0))
            .optional()?;
        Ok(text.flatten().map(|t| serde_json::from_str(&t)).transpose()?)
    }

    /// When something was last done, for reminders and monthly upkeep.
    pub fn done_at(&self, what: &str) -> Result<Option<u64>> {
        let at: Option<i64> =
            self.db().query_row("SELECT at FROM done WHERE what=?1", [what], |r| r.get(0)).optional()?;
        Ok(at.map(|a| a as u64))
    }

    pub fn mark_done(&self, what: &str, at: u64) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO done VALUES (?1, ?2)", params![what, at as i64])?;
        Ok(())
    }
}
