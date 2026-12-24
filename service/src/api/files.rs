//! Files: the type is read from the first bytes, the content is stored encrypted outside the database,
//! and it is only ever handed back as a download.

use std::{collections::BTreeSet, fs, io::Write, path::PathBuf};

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{
    error::{bad, changed, full, not_found, too_large, wrong_type, Answer, ApiError, Result},
    projects,
    session::Session,
    Shared,
};
use crate::{keyring, sponsor::now};

pub const FILE_BYTES: usize = 10 * 1024 * 1024;
pub const FILES_PER_BUNDLE: usize = 10;
const COMPANY_BYTES: u64 = 500 * 1024 * 1024;

/// What the first bytes say, whatever the sender claims.
pub fn kind(body: &[u8]) -> Option<&'static str> {
    if body.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if body.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if body.len() > 12 && body.starts_with(b"RIFF") && &body[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn percent_decode(text: &[u8]) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let hex = text.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (text[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A file name without folders, control or direction characters.
pub fn clean_name(raw: &str) -> String {
    let odd = |c: char| c.is_control() || "/\\:\"<>|?*".contains(c) || ('\u{202a}'..='\u{202e}').contains(&c);
    let name: String = raw.chars().filter(|c| !odd(*c)).take(160).collect();
    let name = name.trim().trim_start_matches('.').to_string();
    if name.is_empty() {
        "file".into()
    } else {
        name
    }
}

pub fn folder(app: &Shared) -> PathBuf {
    app.config.data.join("files")
}

fn write(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    let part = path.with_extension("part");
    let mut file = fs::File::create(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(part, path)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    project_id: String,
}

pub async fn upload(
    State(app): State<Shared>,
    session: Session,
    Query(query): Query<Upload>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (project, _) = projects::open(&app, &session, &query.project_id, None)?;
    let company = projects::companies_of(&app, &session)?
        .into_iter()
        .find(|c| !project.roles(c).is_empty() && session.prepares(&app.store, c).is_ok())
        .ok_or_else(|| super::error::not_allowed("your role only reads"))?;
    if body.is_empty() {
        return Err(bad("the file is empty"));
    }
    if body.len() > FILE_BYTES {
        return Err(too_large("a file has at most 10 MB"));
    }
    let kind = kind(&body).ok_or_else(|| wrong_type("PDF, JPEG, PNG and WebP files only"))?;
    let name = headers.get("x-file-name").map(|h| percent_decode(h.as_bytes())).unwrap_or_default();
    let name = clean_name(&name);
    let id = keyring::id("f_")?;
    let sha256 = keyring::sha(&body);
    let (nonce, sealed) = keyring::seal(&app.key, &id, &body)?;
    fs::create_dir_all(folder(&app)).map_err(anyhow::Error::from)?;
    let path = folder(&app).join(&id);
    write(&path, &sealed)?;
    let stored = app.store.db.write(|db| {
        let used: i64 = db.query_row(
            "SELECT COALESCE(SUM(size),0) FROM files WHERE company=?1 AND deleted IS NULL",
            [&company],
            |r| r.get(0),
        )?;
        if used as u64 + body.len() as u64 > COMPANY_BYTES {
            return Err(full("your company has 500 MB of files; delete unsigned ones to make room"));
        }
        db.execute(
            "INSERT INTO files VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL)",
            params![
                id,
                company,
                project.id,
                sha256,
                body.len() as i64,
                kind,
                name,
                nonce.as_slice(),
                now() as i64
            ],
        )?;
        Ok::<_, ApiError>(())
    });
    if let Err(error) = stored {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(Json(json!({"id": id, "sha256": sha256, "size": body.len(), "type": kind})))
}

struct Stored {
    company: String,
    project: String,
    name: String,
    nonce: Vec<u8>,
}

fn stored(app: &Shared, id: &str) -> Result<Stored> {
    app.store
        .db
        .lock()
        .query_row(
            "SELECT company,project,name,nonce FROM files WHERE id=?1 AND deleted IS NULL",
            [id],
            |r| Ok(Stored { company: r.get(0)?, project: r.get(1)?, name: r.get(2)?, nonce: r.get(3)? }),
        )
        .optional()?
        .ok_or_else(|| not_found("there is no such file"))
}

/// The contracts whose bundles hold this file.
fn lots_of(app: &Shared, id: &str) -> Result<BTreeSet<u32>> {
    let db = app.store.db.lock();
    let mut query =
        db.prepare("SELECT b.lot FROM bundle_files f JOIN bundles b ON b.doc=f.doc WHERE f.file=?1")?;
    let lots = query.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(lots)
}

/// The uploader's company reads its files; others only those attached to a contract they may read.
fn readable(app: &Shared, session: &Session, id: &str, file: &Stored) -> Result<bool> {
    let mine = projects::companies_of(app, session)?;
    if mine.contains(&file.company) {
        return Ok(true);
    }
    let lots = lots_of(app, id)?;
    let Some(project) = crate::views::load(&app.store, &file.project)? else { return Ok(false) };
    Ok(mine.iter().filter(|c| !project.roles(c).is_empty()).any(|company| {
        let sight = project.sight(company);
        lots.iter().any(|lot| *lot == 0 || sight.files.contains(lot))
    }))
}

pub async fn download(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<Response> {
    let missing = || not_found("there is no such file");
    let file = stored(&app, &id).map_err(|_| missing())?;
    if !readable(&app, &session, &id, &file)? {
        return Err(missing());
    }
    let sealed = fs::read(folder(&app).join(&id)).map_err(anyhow::Error::from)?;
    let body = keyring::open(&app.key, &id, &file.nonce, &sealed)?;
    let disposition = format!("attachment; filename*=UTF-8''{}", percent_encode(&file.name));
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_string()),
        (header::CONTENT_DISPOSITION, disposition),
        (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'".to_string()),
    ];
    Ok((headers, body).into_response())
}

/// Whether a bundle's hash stands in the record of a site.
pub fn signed_entry(app: &Shared, site: &str, doc: &str) -> anyhow::Result<Option<u32>> {
    let entries = app.store.entries(site, 0)?;
    Ok(entries.iter().find(|s| s.entry.doc == doc).map(|s| s.entry.seq))
}

pub async fn delete(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let missing = || not_found("there is no such file");
    let file = stored(&app, &id).map_err(|_| missing())?;
    session.prepares(&app.store, &file.company).map_err(|_| missing())?;
    let bundles: Vec<(String, String)> = {
        let db = app.store.db.lock();
        let mut query = db.prepare(
            "SELECT b.doc, b.project FROM bundle_files f JOIN bundles b ON b.doc=f.doc WHERE f.file=?1",
        )?;
        let rows = query.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (doc, project) in &bundles {
        let site: Option<String> = app
            .store
            .db
            .lock()
            .query_row("SELECT site FROM projects WHERE id=?1", [project], |r| r.get(0))
            .optional()?
            .flatten();
        if let Some(site) = site {
            // An application's paper is signed inside its digest, not named by an entry.
            if signed_entry(&app, &site, doc)?.is_some() || app.store.application_has_doc(&site, doc)? {
                return Err(changed("this file stands behind a signed entry and stays").code("signed"));
            }
        }
    }
    app.store.db.write(|db| {
        for (doc, _) in &bundles {
            db.execute("DELETE FROM bundle_files WHERE doc=?1", [doc])?;
            db.execute("DELETE FROM bundles WHERE doc=?1", [doc])?;
        }
        db.execute("UPDATE files SET deleted=?2, name='' WHERE id=?1", params![id, now() as i64])?;
        Ok::<_, ApiError>(())
    })?;
    // A file left behind by a stop here is removed by the sweep.
    let _ = fs::remove_file(folder(&app).join(&id));
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_is_the_content_not_the_name() {
        assert_eq!(kind(b"%PDF-1.7\n"), Some("application/pdf"));
        assert_eq!(kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(kind(b"<html><script>"), None);
        assert_eq!(kind(b"<svg xmlns="), None);
        assert_eq!(clean_name("../../etc/pass\u{202e}wd"), "etcpasswd");
        assert_eq!(clean_name(&percent_decode(b"fatura%20%C5%9F.pdf")), "fatura ş.pdf");
        assert_eq!(clean_name("..."), "file");
    }
}
