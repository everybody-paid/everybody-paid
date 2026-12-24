//! `GET /v1/live`: server-sent events for the user's companies, so that the chain on his screen moves when
//! the network has closed. An event's id continues the stream after a lost connection (`Last-Event-ID`).
//! Who the user is and which companies he has is asked again before every send.

use std::{
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use axum::{
    extract::State,
    http::HeaderMap,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::{
    error::{slow_down, Result},
    projects,
    session::Session,
    Shared,
};
use crate::{
    live::{Beat, MOST, MOST_PER_USER},
    news,
    sponsor::now,
};

fn open_streams() -> &'static Mutex<HashMap<String, usize>> {
    static OPEN: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    OPEN.get_or_init(Mutex::default)
}

/// Counts a stream while it lives.
struct Place(String);

impl Place {
    fn take(user: &str) -> Option<Place> {
        let mut open = open_streams().lock().unwrap_or_else(|p| p.into_inner());
        let all: usize = open.values().sum();
        let own = open.entry(user.to_string()).or_default();
        if all >= MOST || *own >= MOST_PER_USER {
            return None;
        }
        *own += 1;
        Some(Place(user.to_string()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = open_streams().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(count) = open.get_mut(&self.0) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&self.0);
            }
        }
    }
}

struct Watcher {
    app: Shared,
    session: Session,
    /// The last event looked at.
    after: i64,
    waiting: std::collections::VecDeque<Event>,
    beat: watch::Receiver<Beat>,
    _place: Place,
}

/// The accounts of the user's companies, or `None` when the session is over.
fn accounts(app: &Shared, session: &Session) -> Option<BTreeMap<String, String>> {
    let still: Option<i64> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT 1 FROM sessions WHERE id=?1 AND expires>?2",
            params![session.id, now() as i64],
            |r| r.get(0),
        )
        .optional()
        .ok()?;
    still?;
    let companies = projects::companies_of(app, session).ok()?;
    let db = app.store.db.lock();
    let mut found = BTreeMap::new();
    for company in companies {
        let account: Option<Option<String>> = db
            .query_row("SELECT account FROM companies WHERE id=?1", [&company], |r| r.get(0))
            .optional()
            .ok()?;
        if let Some(account) = account.flatten() {
            found.insert(account, company);
        }
    }
    Some(found)
}

struct Row {
    id: i64,
    kind: String,
    lot: u32,
    data: Value,
    at: u64,
}

fn rows_after(app: &Shared, after: i64) -> anyhow::Result<Vec<Row>> {
    let db = app.store.db.lock();
    let mut query = db.prepare(
        "SELECT id, kind, lot, data, at FROM events WHERE id>?1 AND key LIKE 'entry:%' ORDER BY id LIMIT 200",
    )?;
    let rows = query.query_map([after], |r| {
        let data: String = r.get(3)?;
        Ok(Row {
            id: r.get(0)?,
            kind: r.get(1)?,
            lot: r.get(2)?,
            data: serde_json::from_str(&data).unwrap_or_default(),
            at: r.get::<_, i64>(4)? as u64,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Turns what is new into events for this user.
fn gather(watcher: &mut Watcher, accounts: &BTreeMap<String, String>) -> anyhow::Result<()> {
    for row in rows_after(&watcher.app, watcher.after)? {
        let site = row.data["site"].as_str().unwrap_or_default();
        let project: Option<String> = watcher
            .app
            .store
            .db
            .lock()
            .query_row("SELECT id FROM projects WHERE site=?1", [site], |r| r.get(0))
            .optional()?;
        let snapshot = watcher.app.store.snapshot(site)?.unwrap_or_default();
        let Some(list) = news::of(&row.kind, row.lot, &row.data, &snapshot) else {
            // The view is older than the entry: come back after the next reading, but not for ever.
            if now() < row.at + 120 {
                break;
            }
            watcher.after = row.id;
            continue;
        };
        watcher.after = row.id;
        let Some(project) = project else { continue };
        let mine: Vec<_> = list.iter().filter_map(|n| Some((accounts.get(&n.account)?, n))).collect();
        for (index, (company, news)) in mine.iter().enumerate() {
            let data = json!({
                "projectId": project, "lot": news.lot, "seq": row.data["seq"], "kind": row.kind,
                "companyId": company, "role": news.role, "waiting": news.waiting, "at": row.at,
                "amount": news.amount.map(|a| a.to_string()),
                "holdback": news.holdback.map(|a| a.to_string()),
            });
            let mut event = Event::default().data(data.to_string());
            // The id goes on the last of them: a connection lost halfway gets all of them again.
            if index + 1 == mine.len() {
                event = event.id(row.id.to_string());
            }
            watcher.waiting.push_back(event);
        }
    }
    Ok(())
}

async fn next(mut watcher: Watcher) -> Option<(std::result::Result<Event, Infallible>, Watcher)> {
    loop {
        if let Some(event) = watcher.waiting.pop_front() {
            return Some((Ok(event), watcher));
        }
        if watcher.beat.borrow_and_update().closing {
            return None;
        }
        let accounts = accounts(&watcher.app, &watcher.session)?;
        if let Err(error) = gather(&mut watcher, &accounts) {
            crate::log::problem("live", &format!("{error:#}"));
            return None;
        }
        if watcher.waiting.is_empty() {
            // Also every half minute without a beat, so that an ended session is noticed.
            let wait = tokio::time::timeout(Duration::from_secs(30), watcher.beat.changed()).await;
            if matches!(wait, Ok(Err(_))) {
                return None;
            }
        }
    }
}

pub async fn stream(State(app): State<Shared>, session: Session, headers: HeaderMap) -> Result<Response> {
    session.strong()?;
    let place = Place::take(&session.user).ok_or_else(|| slow_down("too many live screens are open"))?;
    let latest: i64 =
        app.store.db.lock().query_row("SELECT COALESCE(MAX(id),0) FROM events", [], |r| r.get(0))?;
    let after = headers
        .get("last-event-id")
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|id| *id >= 0 && *id <= latest)
        .unwrap_or(latest);
    let beat = app.pulse.listen();
    let watcher = Watcher { app, session, after, waiting: Default::default(), beat, _place: place };
    let stream = futures_util::stream::unfold(watcher, next);
    let sse = Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20)));
    // A proxy in front must pass each event on as it comes.
    Ok(([("x-accel-buffering", "no")], sse).into_response())
}
