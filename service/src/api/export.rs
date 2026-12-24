//! Everything a company has here, in one zip file.

use std::{fs, io::Write, path::Path as FilePath};

use axum::{
    body::Body,
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
};
use tokio::{io::AsyncReadExt, sync::Mutex};
use zip::{write::SimpleFileOptions, ZipWriter};

use super::{
    error::{slow_down, Result},
    files, rows,
    session::Session,
    Shared,
};
use crate::{keyring, views};

/// One export at a time: each needs disk and processor.
static BUSY: Mutex<()> = Mutex::const_new(());
const MOST_BYTES: u64 = 200 * 1024 * 1024;

/// The archive on disk, unlinked: it goes away with the last read of it.
fn scratch(folder: &FilePath) -> anyhow::Result<(fs::File, fs::File)> {
    let path = folder.join(format!("export-{}.zip", keyring::id("x_")?));
    let write = fs::File::options().write(true).read(true).create_new(true).open(&path)?;
    let read = fs::File::open(&path)?;
    fs::remove_file(&path)?;
    Ok((write, read))
}

pub async fn company(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
) -> Result<Response> {
    session.admin(&app.store, &id)?;
    let _turn = BUSY.try_lock().map_err(|_| slow_down("another export is being made; try again shortly"))?;
    let (write, read) = scratch(&app.config.data)?;
    let mut zip = ZipWriter::new(write);
    let options = SimpleFileOptions::default();
    let mut put = |name: String, bytes: &[u8]| -> anyhow::Result<()> {
        zip.start_file(name, options)?;
        zip.write_all(bytes)?;
        Ok(())
    };
    let (data, files_of) = {
        let db = app.store.db.lock();
        let data = rows(
            &db,
            "SELECT json_object('id',id,'name',name,'street',street,'postcode',postcode,'city',city,
             'country',country,'registrationNumber',reg_number,'register',register,'account',account)
             FROM companies WHERE id=?1",
            [&id],
        )?;
        let members = rows(
            &db,
            "SELECT json_object('name',u.name,'email',u.email,'role',m.role) FROM members m
             JOIN users u ON u.id=m.user WHERE m.company=?1",
            [&id],
        )?;
        let files = rows(
            &db,
            "SELECT json_object('id',id,'name',name,'sha256',sha256,'size',size,'project',project) FROM files
             WHERE company=?1 AND deleted IS NULL",
            [&id],
        )?;
        (serde_json::json!({"company": data, "members": members, "files": files}), files)
    };
    put("company.json".into(), serde_json::to_string_pretty(&data)?.as_bytes())?;
    for project_id in views::projects_of(&app.store, &id)? {
        let Some(project) = views::load(&app.store, &project_id)? else { continue };
        let folder = format!("projects/{project_id}");
        put(format!("{folder}/project.json"), serde_json::to_string_pretty(&project.view(&id))?.as_bytes())?;
        let Some(site) = &project.site else { continue };
        let sight = project.sight(&id);
        let entries: Vec<_> = app
            .store
            .entries(site, 0)?
            .into_iter()
            .filter(|s| {
                let paid = crate::payment::Payment::of(&s.entry);
                s.entry.lot == 0
                    || sight.lots.contains(&s.entry.lot)
                    || paid.is_some_and(|p| p.touches(|lot| sight.lots.contains(&lot)))
            })
            .map(|s| serde_json::json!({"entry": s.entry, "tx": s.tx}))
            .collect();
        put(format!("{folder}/entries.json"), serde_json::to_string_pretty(&entries)?.as_bytes())?;
        if let Some(snapshot) = &project.snapshot {
            let names = |account: &str| project.name_of(account);
            let only = |lot: u32| sight.lots.contains(&lot);
            let view = crate::papers::View { title: &project.name, names: &names, only: &only };
            let paper = crate::papers::statement(snapshot, &app.store.entries(site, 0)?, &view)?.finish()?;
            put(format!("{folder}/statement.pdf"), &paper)?;
        }
    }
    let mut total = 0u64;
    for file in files_of {
        let file_id = file["id"].as_str().unwrap_or_default().to_string();
        total += file["size"].as_u64().unwrap_or(0);
        if total > MOST_BYTES {
            put("files/README.txt".into(), b"Not all files fit; download the others one by one.")?;
            break;
        }
        let nonce: Vec<u8> =
            app.store.db.lock().query_row("SELECT nonce FROM files WHERE id=?1", [&file_id], |r| r.get(0))?;
        let sealed = fs::read(files::folder(&app).join(&file_id)).map_err(anyhow::Error::from)?;
        let name = files::clean_name(file["name"].as_str().unwrap_or("file"));
        put(format!("files/{file_id}-{name}"), &keyring::open(&app.key, &file_id, &nonce, &sealed)?)?;
    }
    zip.finish().map_err(anyhow::Error::from)?;
    // Sent from the disk in pieces, never held in memory as a whole.
    let pieces = futures_util::stream::unfold(tokio::fs::File::from_std(read), |mut file| async move {
        let mut piece = vec![0; 64 * 1024];
        match file.read(&mut piece).await {
            Ok(0) => None,
            Ok(n) => {
                piece.truncate(n);
                Some((Ok::<_, std::io::Error>(piece), file))
            }
            Err(error) => Some((Err(error), file)),
        }
    });
    let headers = [
        (header::CONTENT_TYPE, "application/zip"),
        (header::CONTENT_DISPOSITION, "attachment; filename=\"everybody-paid-company.zip\""),
    ];
    Ok((headers, Body::from_stream(pieces)).into_response())
}
