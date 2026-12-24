//! The one SQLite connection, its migrations, and small helpers. Migrations are applied at start, each
//! in one transaction, and recorded in `PRAGMA user_version`. A released migration is never edited.

use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use anyhow::{bail, Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

const MIGRATIONS: [&str; 8] = [
    include_str!("../migrations/0001_chain.sql"),
    include_str!("../migrations/0002_people.sql"),
    include_str!("../migrations/0003_companies.sql"),
    include_str!("../migrations/0004_projects.sql"),
    include_str!("../migrations/0005_files.sql"),
    include_str!("../migrations/0006_jobs.sql"),
    include_str!("../migrations/0007_chain_pay.sql"),
    include_str!("../migrations/0008_sign_in_origins.sql"),
];

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &str) -> Result<Self> {
        let mut db = Connection::open(path).with_context(|| format!("cannot open {path}"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;",
        )?;
        migrate(&mut db)?;
        Ok(Db(Arc::new(Mutex::new(db))))
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves no half-written transaction behind.
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Runs `work` in one write transaction: everything or nothing.
    pub fn write<T, E: From<rusqlite::Error>>(
        &self,
        work: impl FnOnce(&Transaction) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut db = self.lock();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = work(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    pub fn read<T, E>(&self, work: impl FnOnce(&Connection) -> Result<T, E>) -> Result<T, E> {
        work(&self.lock())
    }
}

fn migrate(db: &mut Connection) -> Result<()> {
    let have: usize = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if have > MIGRATIONS.len() {
        bail!("this database is from a newer version of the service");
    }
    for (number, sql) in MIGRATIONS.iter().enumerate().skip(have) {
        let tx = db.transaction()?;
        tx.execute_batch(sql).with_context(|| format!("migration {}", number + 1))?;
        tx.pragma_update(None, "user_version", number + 1)?;
        tx.commit()?;
    }
    Ok(())
}
