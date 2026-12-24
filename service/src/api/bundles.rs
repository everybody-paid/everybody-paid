//! A bundle: the files and the note behind one signature. Its hash is the `doc` that goes on the chain,
//! computed over exactly the bytes returned as `manifest`.

use std::collections::BTreeMap;

use axum::{
    extract::{Path, State},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    error::{bad, mismatch, not_allowed, not_found, Answer, ApiError, Body},
    files::{self, FILES_PER_BUNDLE},
    projects, rows,
    session::Session,
    Shared,
};
use crate::{keyring, sponsor::now};

const KINDS: [&str; 11] = [
    "agreement",
    "application",
    "invoice",
    "completion",
    "certificate",
    "rejection",
    "claim",
    "answer",
    "decision",
    "change",
    "refund",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct New {
    project_id: String,
    #[serde(default)]
    lot: u32,
    kind: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    file_ids: Vec<String>,
    /// An application for payment: progress by trade.
    #[serde(default)]
    lines: Vec<Line>,
    /// An application for payment: why a company below is left out, by the number of its contract.
    #[serde(default)]
    reasons: BTreeMap<u32, String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    trade: String,
    /// Smallest units, as text.
    contract_sum: String,
    percent_done: f64,
    amount: String,
}

const MOST_LINES: usize = 40;
/// The contract lets 40 companies below one contract have an application waiting.
const MOST_REASONS: usize = 40;

fn progress(lines: &[Line]) -> super::error::Result<()> {
    let sum = |text: &str| text.parse::<i128>().is_ok_and(|n| n >= 0);
    if lines.len() > MOST_LINES {
        return Err(bad("40 trades are the most").field("lines"));
    }
    for line in lines {
        let trade = line.trade.trim();
        if trade.is_empty() || trade.chars().count() > 120 || trade.chars().any(char::is_control) {
            return Err(bad("a trade is named with 1 to 120 characters").field("lines"));
        }
        if !sum(&line.contract_sum) || !sum(&line.amount) || !(0.0..=100.0).contains(&line.percent_done) {
            return Err(bad("sums are not below zero, progress is 0 to 100 percent").field("lines"));
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct Manifest<'a> {
    v: u32,
    site: &'a str,
    kind: &'a str,
    lot: u32,
    note: &'a str,
    files: Vec<Item>,
    // Absent for the other kinds, so that their bytes and hashes stay as they were.
    #[serde(skip_serializing_if = "<[Line]>::is_empty")]
    lines: &'a [Line],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    reasons: &'a BTreeMap<u32, String>,
}

#[derive(Serialize)]
struct Item {
    sha256: String,
    size: u64,
    r#type: String,
}

pub async fn create(State(app): State<Shared>, session: Session, Body(new): Body<New>) -> Answer {
    let (project, _) = projects::open(&app, &session, &new.project_id, None)?;
    let company = projects::companies_of(&app, &session)?
        .into_iter()
        .find(|c| {
            !project.roles(c).is_empty()
                && (new.lot == 0 || project.sight(c).lots.contains(&new.lot))
                && session.prepares(&app.store, c).is_ok()
        })
        .ok_or_else(|| not_allowed("you may not prepare documents for this contract"))?;
    if !KINDS.contains(&new.kind.as_str()) {
        return Err(bad("that is no kind of document").field("kind"));
    }
    let note = new.note.trim().replace("\r\n", "\n");
    if note.chars().count() > 4_000 || note.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad("a note has at most 4,000 characters").field("note"));
    }
    if new.file_ids.len() > FILES_PER_BUNDLE {
        return Err(bad("ten files are the most").field("fileIds"));
    }
    if new.kind != "application" && (!new.lines.is_empty() || !new.reasons.is_empty()) {
        return Err(bad("only an application for payment has progress by trade").field("lines"));
    }
    progress(&new.lines)?;
    let reason = |r: &String| !r.trim().is_empty() && r.chars().count() <= 500;
    if new.reasons.len() > MOST_REASONS || !new.reasons.values().all(reason) {
        return Err(bad("a reason has 1 to 500 characters").field("reasons"));
    }
    if note.is_empty() && new.file_ids.is_empty() && new.lines.is_empty() {
        return Err(bad("add a note or a file"));
    }
    let mut items = Vec::new();
    for id in &new.file_ids {
        let item = app
            .store
            .db
            .lock()
            .query_row(
                "SELECT sha256,size,type FROM files WHERE id=?1 AND company=?2 AND project=?3 AND deleted IS NULL",
                params![id, company, project.id],
                |r| Ok(Item { sha256: r.get(0)?, size: r.get::<_, i64>(1)? as u64, r#type: r.get(2)? }),
            )
            .optional()?
            .ok_or_else(|| mismatch("one of the files is not there").field("fileIds"))?;
        items.push(item);
    }
    let site = project.site.clone().unwrap_or_default();
    let manifest = serde_json::to_string(&Manifest {
        v: 1,
        site: &site,
        kind: &new.kind,
        lot: new.lot,
        note: &note,
        files: items,
        lines: &new.lines,
        reasons: &new.reasons,
    })?;
    let doc = keyring::sha(manifest.as_bytes());
    app.store.db.write(|db| {
        db.execute(
            "INSERT OR IGNORE INTO bundles VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![doc, site, project.id, new.lot, new.kind, note, manifest, company, now() as i64],
        )?;
        for (position, file) in new.file_ids.iter().enumerate() {
            db.execute(
                "INSERT OR IGNORE INTO bundle_files VALUES (?1,?2,?3)",
                params![doc, file, position as u32],
            )?;
        }
        Ok::<_, ApiError>(())
    })?;
    Ok(Json(json!({"doc": doc})))
}

pub async fn one(State(app): State<Shared>, session: Session, Path(doc): Path<String>) -> Answer {
    let missing = || not_found("there is no such document");
    let mine = projects::companies_of(&app, &session)?;
    let found: Option<(String, String, u32, String, String, String)> = app
        .store
        .db
        .lock()
        .query_row("SELECT project,site,lot,kind,manifest,company FROM bundles WHERE doc=?1", [&doc], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .optional()?;
    let (project, site, lot, kind, manifest, company) = found.ok_or_else(missing)?;
    let project = crate::views::load(&app.store, &project)?.ok_or_else(missing)?;
    let allowed = mine.contains(&company)
        || mine
            .iter()
            .filter(|c| !project.roles(c).is_empty())
            .any(|c| lot == 0 || project.sight(c).files.contains(&lot));
    if !allowed {
        return Err(missing());
    }
    let list = rows(
        &app.store.db.lock(),
        "SELECT json_object('id',f.id,'sha256',f.sha256,'size',f.size,'type',f.type,'name',f.name)
         FROM bundle_files b JOIN files f ON f.id=b.file WHERE b.doc=?1 ORDER BY b.position",
        [&doc],
    )?;
    let site = project.site.clone().unwrap_or(site);
    let entry = if site.is_empty() { None } else { files::signed_entry(&app, &site, &doc)? };
    Ok(Json(
        json!({"doc": doc, "kind": kind, "lot": lot, "manifest": manifest, "files": list, "entry": entry}),
    ))
}
