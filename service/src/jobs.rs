//! The work that goes on without anybody: following the chain, settling calls, mail, releasing what is
//! due, reminders, the fee account, backups and alarms. Every step is safe to repeat after a stop.

use std::{fs, time::Duration};

use anyhow::Result;
use rusqlite::params;
use serde_json::json;
use tokio::sync::watch;

use crate::{
    api::Shared,
    backup, crank, follow, log, mail,
    mail::Sender,
    notify, push,
    sponsor::{account, calls, now},
};

const ALARM_AGAIN: u64 = 6 * 3600;

/// One mail per kind of trouble every six hours.
fn alarm(app: &Shared, kind: &str, text: &str) -> Result<()> {
    log::problem(kind, text);
    let Some(to) = &app.config.alarm_email else { return Ok(()) };
    let what = format!("alarm {kind}");
    let at = now();
    if app.store.done_at(&what)?.is_some_and(|last| at < last + ALARM_AGAIN) {
        return Ok(());
    }
    let body = format!("{text}\n{}/status", app.config.origin);
    mail::queue(&app.store.db.lock(), to, "alarm", &format!("Everybody Paid alarm: {kind}"), &body, "", at)?;
    app.store.mark_done(&what, at)?;
    Ok(())
}

/// Mail has a loop of its own: a sign-in code must not wait for a long catch-up with the chain.
async fn post(app: Shared, sender: Sender, mut stop: watch::Receiver<bool>) {
    if let Err(error) = mail::recover(&app.store) {
        log::problem("mail", &format!("{error:#}"));
    }
    while !*stop.borrow() {
        if let Err(error) = notify::events(&app.store, &app.config, &app.key, now()) {
            log::problem("events", &format!("{error:#}"));
        }
        match mail::flush(&app.store, &sender, now()).await {
            // More is waiting: go on at once.
            Ok(sent) if sent == mail::ROUND => app.wake.notify_one(),
            Ok(_) => {}
            Err(error) => log::problem("mail", &format!("{error:#}")),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(2)) => {}
            () = app.wake.notified() => {}
            _ = stop.changed() => {}
        }
    }
}

/// Frequent work: what a waiting user feels.
async fn quick(app: &Shared) {
    if let Err(error) = read(app).await {
        log::problem("follower", &format!("{error:#}"));
    }
    if let Err(error) = calls::settle_open(&app.store, &app.chain.rpc, now()).await {
        log::problem("settle", &format!("{error:#}"));
    }
}

/// Reads the chain. Whoever watches hears of new entries before the views are read again, and once more
/// after, for what only a fresh view can tell.
async fn read(app: &Shared) -> Result<()> {
    let changed = follow::step(&app.chain, &app.store, &app.config.factory, app.config.start_ledger).await?;
    let news = !changed.is_empty();
    if news {
        app.pulse.beat();
    }
    let finished = follow::finish(&app.chain, &app.store, changed).await;
    if news {
        app.pulse.beat();
    }
    finished?;
    app.note_health(|h| h.follower_at = now());
    let wake = push::due(&app.store, now())?;
    push::send(app.store.clone(), &app.vapid, wake, now());
    Ok(())
}

/// Once a minute: dates, upkeep and the state of everything.
async fn minute(app: &Shared) -> Result<()> {
    match app.chain.rpc.call("getHealth", json!({})).await {
        Ok(health) => {
            let closed: u64 =
                health["latestLedgerCloseTime"].as_str().and_then(|t| t.parse().ok()).unwrap_or(0);
            app.note_health(|h| h.ledger_age = now().saturating_sub(closed));
        }
        Err(error) => {
            app.note_health(|h| h.ledger_age = 3_600);
            if now().saturating_sub(app.health().follower_at) > 600 {
                alarm(app, "network", &format!("Stellar's test network does not answer: {error}"))?;
            }
        }
    }
    let lag = follow::lag(&app.store)?;
    let gaps: u64 = app.store.db.lock().query_row(
        "SELECT COUNT(*) FROM sites WHERE snapshot IS NOT NULL AND complete=0",
        [],
        |r| r.get(0),
    )?;
    app.note_health(|h| {
        h.lag_ledgers = lag;
        h.gaps = gaps;
    });
    if lag > 1_000 {
        alarm(app, "follower", &format!("the record is {lag} ledgers behind"))?;
    }
    if app.store.meta("reset_at")?.and_then(|v| v.parse::<u64>().ok()).is_some_and(|at| now() < at + 120) {
        alarm(app, "reset", "the test network was reset; sites and accounts there are gone")?;
    }
    match app.sponsor.keep_funded().await {
        Ok(balance) => {
            let low = balance < account::ALARM_BELOW;
            app.note_health(|h| {
                h.sponsor_ok = !low;
                h.sponsor_xlm = (balance / 10_000_000).max(0) as u64;
            });
            if low {
                alarm(app, "fees", "the fee account is nearly empty and could not be refilled")?;
            }
        }
        Err(error) => {
            log::problem("fees", &format!("{error:#}"));
            alarm(app, "fees", "the fee account could not be checked or refilled")?;
        }
    }
    match crank::turn(&app.chain, &app.sponsor, &app.store, now()).await {
        Ok(done) => done.iter().for_each(|line| log::line("crank", json!({"done": line}))),
        Err(error) => log::problem("crank", &format!("{error:#}")),
    }
    notify::dates(&app.store, &app.config, &app.key, now())?;
    Ok(())
}

/// Old rows and files nothing points to.
fn sweep(app: &Shared) -> Result<()> {
    let at = now() as i64;
    {
        let db = app.store.db.lock();
        db.execute("DELETE FROM sessions WHERE expires<?1", [at])?;
        db.execute("DELETE FROM challenges WHERE expires<?1", [at])?;
        db.execute("DELETE FROM codes WHERE expires<?1 AND hour<?2", params![at, at / 3600 - 24])?;
        db.execute("DELETE FROM guesses WHERE hour<?1", [at / 3600 - 24])?;
        db.execute("DELETE FROM outbox WHERE state IN ('sent','failed') AND created<?1", [at - 30 * 86_400])?;
        db.execute(
            "DELETE FROM events WHERE handled=1 AND at<?1 AND key NOT LIKE 'entry:%'",
            [at - 90 * 86_400],
        )?;
    }
    let Ok(list) = fs::read_dir(app.config.data.join("files")) else { return Ok(()) };
    for entry in list.filter_map(Result::ok) {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > Duration::from_secs(3600)));
        let id = entry.file_name().to_string_lossy().into_owned();
        let known: bool = app.store.db.lock().query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE id=?1 AND deleted IS NULL)",
            [&id],
            |r| r.get(0),
        )?;
        if old && !known {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn daily(app: &Shared) -> Result<()> {
    sweep(app)?;
    let Some(dir) = &app.config.backup else { return Ok(()) };
    let last: u64 = app.store.meta("backup_at")?.and_then(|v| v.parse().ok()).unwrap_or(0);
    if now() < last + 86_400 {
        return Ok(());
    }
    let database = std::path::Path::new(&app.config.database);
    match backup::run(&app.store, database, &app.config.data, dir, &app.key, now()) {
        Ok(report) => log::line("backup", json!({"report": report})),
        Err(error) => alarm(app, "backup", &format!("the backup failed: {error:#}"))?,
    }
    Ok(())
}

/// Once a minute: what time has made due, the fee account, reminders; once a day the backup.
async fn upkeep(app: Shared, mut stop: watch::Receiver<bool>) {
    while !*stop.borrow() {
        if let Err(error) = minute(&app).await {
            log::problem("minute", &format!("{error:#}"));
        }
        if let Err(error) = daily(&app) {
            log::problem("daily", &format!("{error:#}"));
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(60)) => {}
            _ = stop.changed() => {}
        }
    }
}

/// Runs until told to stop. A piece of work that has begun is finished first.
pub async fn run(app: Shared, sender: Sender, mut stop: watch::Receiver<bool>) {
    let mail = tokio::spawn(post(app.clone(), sender, stop.clone()));
    // A new install has no fee account yet, and the first person must not wait for the first minute.
    if let Err(error) = app.sponsor.keep_funded().await {
        log::problem("fees", &format!("{error:#}"));
    }
    // Releasing what is due and keeping contracts alive sends one transaction after another. It runs beside
    // the reading, so that a payment made meanwhile is on the screens at once.
    let upkeep = tokio::spawn(upkeep(app.clone(), stop.clone()));
    while !*stop.borrow() {
        quick(&app).await;
        // With somebody watching a screen, look more often.
        let pause = if app.pulse.watching() > 0 { 2 } else { 5 };
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(pause)) => {}
            _ = stop.changed() => {}
        }
    }
    // A panic in it ends this task too, and with it the process: see `serve`.
    upkeep.await.expect("the upkeep task");
    let _ = mail.await;
}
