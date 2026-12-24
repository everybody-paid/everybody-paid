//! What anybody may do: send what is due and keep the contracts alive. And the reminders.

use anyhow::Result;

use crate::{
    calendar,
    chain::{self, Chain},
    follow,
    scval::u32v,
    sponsor::{calls, Sponsor},
    store::Store,
    text,
};

const MONTH: u64 = 30 * 86_400;
/// A receiver the token refuses stays due. Sending again every minute would only burn fees.
const RETRY_RELEASE: u64 = 6 * 3600;

/// Releases every lot with something due, and touches each lot once a month. Returns what was done.
pub async fn turn(chain: &Chain, sponsor: &Sponsor, store: &Store, now: u64) -> Result<Vec<String>> {
    let mut done = Vec::new();
    for row in store.sites()? {
        let Some(mut snapshot) = row.snapshot else { continue };
        // A period that runs out writes no event. Once a date has passed, the stored view is old.
        let past = |e: &calendar::Event| e.what != calendar::APPLICATION_ENDS && e.at <= now;
        if calendar::of(&snapshot).iter().any(past) {
            match follow::refresh(chain, store, &row.site).await {
                Ok(fresh) => snapshot = fresh,
                Err(error) => done.push(format!("reading {} again: {error}", row.site)),
            }
        }
        for lot in snapshot["lots"].as_array().into_iter().flatten() {
            let id = lot["id"].as_u64().unwrap_or(0) as u32;
            let status = lot["status"].as_u64().unwrap_or(0);
            let due: i128 = lot["due"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
            let what = format!("touch {} {id}", row.site);
            let sent_due = format!("release {} {id} {due}", row.site);
            let function = if due > 0 {
                if store.done_at(&sent_due)?.is_some_and(|at| now < at + RETRY_RELEASE) {
                    continue;
                }
                "release"
            } else if (1..=3).contains(&status) && store.done_at(&what)?.is_none_or(|at| now >= at + MONTH) {
                "touch"
            } else {
                continue;
            };
            // Sent before a restart and not yet settled: not a second time.
            if calls::pending(store, &row.site, function, id)? {
                continue;
            }
            let call = chain::call(&row.site, function, vec![u32v(id)])?;
            match sponsor.submit(call, vec![]).await {
                Ok(sent) if sent.success => {
                    store.mark_done(if function == "touch" { &what } else { &sent_due }, now)?;
                    let amount = if due > 0 { format!(" {}", text::money(due)) } else { String::new() };
                    done.push(format!(
                        "{function}{amount}, site {}, contract {id}, tx {}",
                        row.site, sent.hash
                    ));
                }
                Ok(sent) => done.push(format!("{function} of contract {id} failed, tx {}", sent.hash)),
                Err(error) => done.push(format!("{function} of contract {id}: {error}")),
            }
        }
    }
    Ok(done)
}

/// Dates that enter the window, each reported once. Nothing is sent to anybody: the service says it in
/// its own output, and the calendar file carries the same dates with alarms.
pub fn reminders(store: &Store, now: u64, window: u64) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    for row in store.sites()? {
        let Some(snapshot) = row.snapshot else { continue };
        let title = snapshot["terms"]["title"].as_str().unwrap_or_default();
        for e in calendar::within(&calendar::of(&snapshot), now, window) {
            let what = format!("remind {} {} {} {}", row.site, e.lot, e.what, e.at);
            if store.done_at(&what)?.is_none() {
                store.mark_done(&what, now)?;
                lines.push(format!("{title}, contract {}, {}: {}", e.lot, text::date(e.at), e.text));
            }
        }
    }
    Ok(lines)
}
