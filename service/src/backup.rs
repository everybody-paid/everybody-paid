//! A copy of the database and the encrypted files. The key files are not in it: they are kept elsewhere
//! by hand, once.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, ensure, Context, Result};
use rusqlite::Connection;

use crate::{keyring, store::Store};

const KEPT: usize = 14;

fn copy_files(from: &Path, to: &Path) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut count = 0;
    let Ok(list) = fs::read_dir(from) else { return Ok(0) };
    for entry in list {
        let entry = entry?;
        if entry.path().extension().is_none() {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
            count += 1;
        }
    }
    Ok(count)
}

/// Writes `<dir>/<time>/` and returns it. The database is copied first: a file uploaded meanwhile is an
/// extra file in the copy, never a row without its file.
pub fn write(database: &Path, data: &Path, dir: &Path, now: u64) -> Result<PathBuf> {
    let folder = dir.join(format!("holdback-{now:012}"));
    let part = dir.join(format!(".part-{now:012}"));
    fs::create_dir_all(&part)?;
    let db = Connection::open(database)?;
    db.busy_timeout(std::time::Duration::from_secs(30))?;
    db.execute("VACUUM INTO ?1", [part.join("holdback.sqlite").to_string_lossy()])?;
    copy_files(&data.join("files"), &part.join("files"))?;
    fs::rename(&part, &folder).context("cannot put the backup in place")?;
    Ok(folder)
}

/// Removes all but the newest copies.
pub fn prune(dir: &Path) -> Result<()> {
    let mut copies: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("holdback-")))
        .collect();
    copies.sort();
    let over = copies.len().saturating_sub(KEPT);
    for old in &copies[..over] {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

/// Puts a copy back into an empty data folder and checks it: the database is sound and every file it
/// names decrypts with the key and matches its hash.
pub fn restore(copy: &Path, data: &Path, database: &Path, key: &[u8; 32]) -> Result<String> {
    if database.exists() || fs::read_dir(data.join("files")).is_ok_and(|mut d| d.next().is_some()) {
        bail!("{} is not empty; restore only into an empty folder", data.display());
    }
    fs::create_dir_all(data)?;
    fs::copy(copy.join("holdback.sqlite"), database).context("the copy holds no database")?;
    copy_files(&copy.join("files"), &data.join("files"))?;
    let store = Store::open(&database.to_string_lossy())?;
    let db = store.db.lock();
    let sound: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(sound == "ok", "the database is damaged: {sound}");
    let mut query = db.prepare("SELECT id, nonce, sha256 FROM files WHERE deleted IS NULL")?;
    let rows: Vec<(String, Vec<u8>, String)> =
        query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, nonce, sha256) in &rows {
        let sealed =
            fs::read(data.join("files").join(id)).with_context(|| format!("file {id} is missing"))?;
        let plain = keyring::open(key, id, nonce, &sealed)?;
        ensure!(keyring::sha(&plain) == *sha256, "file {id} does not match its hash");
    }
    let users: u64 = db.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
    let entries: u64 = db.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))?;
    Ok(format!("restored {users} users, {entries} entries, {} files, all checked", rows.len()))
}

/// Makes a copy, restores it into a scratch folder to see that it can be, and notes both.
pub fn run(
    store: &Store,
    database: &Path,
    data: &Path,
    dir: &Path,
    key: &[u8; 32],
    now: u64,
) -> Result<String> {
    let copy = write(database, data, dir, now)?;
    store.set_meta("backup_at", &now.to_string())?;
    let scratch = dir.join(format!(".restore-test-{now:012}"));
    let tested = restore(&copy, &scratch, &scratch.join("holdback.sqlite"), key);
    let _ = fs::remove_dir_all(&scratch);
    let report = tested?;
    store.set_meta("restore_tested", &now.to_string())?;
    prune(dir)?;
    Ok(report)
}
