//! Against data recorded from testnet on 23 December 2026 (one run of `holdback demo`). No network:
//! a local server plays the RPC.

use std::sync::{Arc, Mutex};

use axum::{extract::State, routing::post, Json, Router};
use holdback::{
    calendar, chain::Chain, follow, papers, record, record::Statement, rpc::Rpc, store::Store, totals::Totals,
};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(path).expect(name)).expect(name)
}

fn statement() -> Statement {
    serde_json::from_value(fixture("statement.json")).unwrap()
}

#[derive(Clone)]
struct Fake {
    events: Arc<Vec<Value>>,
    /// Events per answer.
    page: usize,
    served: Arc<Mutex<Vec<String>>>,
}

/// Answers like the RPC: a page of events after the cursor, and the next cursor.
async fn answer(State(fake): State<Fake>, Json(request): Json<Value>) -> Json<Value> {
    let result = match request["method"].as_str().unwrap() {
        "getHealth" => json!({"oldestLedger": 1}),
        "getEvents" => {
            let from = request["params"]["pagination"]["cursor"]
                .as_str()
                .and_then(|c| c.strip_prefix("1-"))
                .map_or(0, |n| n.parse::<usize>().unwrap());
            fake.served.lock().unwrap().push(format!("from {from}"));
            let to = (from + fake.page).min(fake.events.len());
            json!({"events": fake.events[from..to], "cursor": format!("1-{to}"), "latestLedger": 100})
        }
        // `is_site`, asked when a site's first entry arrives before the factory's notice of it.
        "simulateTransaction" => json!({"results": [{"xdr": "AAAAAAAAAAE="}]}),
        other => panic!("unexpected call {other}"),
    };
    Json(json!({"jsonrpc": "2.0", "id": 1, "result": result}))
}

async fn fake_rpc(events: Vec<Value>, page: usize) -> (Chain, Fake) {
    let fake = Fake { events: Arc::new(events), page, served: Arc::default() };
    let router = Router::new().route("/", post(answer)).with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (Chain::new(Rpc::new(&url).unwrap()).unwrap(), fake)
}

fn recorded_events() -> (Vec<Value>, String, String) {
    let file = fixture("events.json");
    let text = |name: &str| file[name].as_str().unwrap().to_string();
    (file["events"].as_array().unwrap().clone(), text("factory"), text("site"))
}

#[test]
fn the_tip_of_both_recorded_sites_is_the_contracts() {
    let first: Statement = serde_json::from_value(fixture("opened.json")).unwrap();
    for file in [first, statement()] {
        assert_eq!(record::tip(&file.site, &file.terms, &file.entries).unwrap(), file.tip);
    }
}

#[test]
fn a_changed_missing_or_moved_entry_is_found() {
    let file = statement();
    let tip = |entries: &[record::Entry]| record::tip(&file.site, &file.terms, entries);
    let mut changed = file.entries.clone();
    changed[7].amounts[0] += 1;
    assert_ne!(tip(&changed).unwrap(), file.tip);
    let mut gap = file.entries.clone();
    gap.remove(5);
    assert_eq!(tip(&gap).unwrap_err().to_string(), "entry 6 is missing");
    assert_ne!(tip(&file.entries[..20]).unwrap(), file.tip);
    let mut other_terms = file.terms.clone();
    other_terms.min_own_bps = 0;
    assert_ne!(record::tip(&file.site, &other_terms, &file.entries).unwrap(), file.tip);
}

#[tokio::test]
async fn follows_in_pages_restarts_and_counts_nothing_twice() {
    let (events, factory, site) = recorded_events();
    let file = statement();
    let path = std::env::temp_dir().join(format!("holdback-test-{}.sqlite", std::process::id()));
    let path = path.to_str().unwrap().to_string();
    let _ = std::fs::remove_file(&path);

    // Half of the events, then the service stops.
    let (chain, _) = fake_rpc(events[..11].to_vec(), 4).await;
    let store = Store::open(&path).unwrap();
    let changed = follow::step(&chain, &store, &factory, 0).await.unwrap();
    // The window also holds the openings of earlier runs; only this site has its entries in the file.
    assert!(changed.contains(&site));
    let before = store.entries(&site, 0).unwrap().len();
    assert!(before > 0 && before < file.entries.len());
    drop(store);

    // It starts again and reads on from the stored position.
    let (chain, fake) = fake_rpc(events.clone(), 4).await;
    let store = Store::open(&path).unwrap();
    follow::step(&chain, &store, &factory, 0).await.unwrap();
    assert_eq!(fake.served.lock().unwrap()[0], "from 11");
    let stored: Vec<_> = store.entries(&site, 0).unwrap().into_iter().map(|s| s.entry).collect();
    assert_eq!(stored, file.entries);

    // The same events once more add nothing.
    store.forget_cursor().unwrap();
    follow::step(&chain, &store, &factory, 0).await.unwrap();
    assert_eq!(store.entries(&site, 0).unwrap().len(), file.entries.len());

    let snapshot = fixture("snapshot.json");
    assert!(follow::is_complete(&store, &site, &snapshot).unwrap());
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_record_with_a_hole_is_not_called_complete() {
    let (events, factory, site) = recorded_events();
    let tenth = events.iter().filter(|e| e["contractId"] == site.as_str()).nth(9).unwrap()["id"].clone();
    let holed: Vec<Value> = events.iter().filter(|e| e["id"] != tenth).cloned().collect();
    let (chain, _) = fake_rpc(holed, 100).await;
    let store = Store::open(":memory:").unwrap();
    follow::step(&chain, &store, &factory, 0).await.unwrap();
    assert!(!follow::is_complete(&store, &site, &fixture("snapshot.json")).unwrap());
}

#[test]
fn an_entry_that_differs_from_the_stored_one_is_refused() {
    let file = statement();
    let store = Store::open(":memory:").unwrap();
    let stored = |entry: &record::Entry| {
        (file.site.clone(), holdback::store::Stored { entry: entry.clone(), tx: "a".into() })
    };
    assert_eq!(store.commit(&[], &[stored(&file.entries[0])], Some("1-1")).unwrap(), 1);
    let mut other = file.entries[0].clone();
    other.at += 1;
    assert!(store.commit(&[], &[stored(&file.entries[1]), stored(&other)], Some("1-2")).is_err());
    // Nothing of that batch stayed, and the reading position did not move.
    assert_eq!(store.entries(&file.site, 0).unwrap().len(), 1);
    assert_eq!(store.cursor().unwrap().as_deref(), Some("1-1"));
}

#[test]
fn sums_of_the_entries_are_the_contracts_numbers() {
    let file = statement();
    let totals = Totals::of(&file.entries);
    let snapshot = fixture("snapshot.json");
    assert_eq!(totals.differences(&snapshot), Vec::<String>::new());
    assert_eq!(totals.owed(), 200_000_000);
    assert_eq!(totals.lots[&2].released, 260_000_000);
    assert_eq!(totals.lots[&2].awarded, 40_000_000);

    let mut wrong = snapshot.clone();
    wrong["lots"][0]["held"] = json!("1");
    assert_eq!(totals.differences(&wrong).len(), 1);
}

#[test]
fn calendar_and_documents_from_the_recorded_site() {
    let snapshot = fixture("snapshot.json");
    let events = calendar::of(&snapshot);
    // Only the main works are still open: their longstop date and their last day.
    let what: Vec<_> = events.iter().map(|e| (e.lot, e.what)).collect();
    assert_eq!(what, vec![(1, "completed_by_date"), (1, "last_day")]);
    assert_eq!(calendar::within(&events, events[0].at - 10, 20).len(), 1);
    assert!(calendar::within(&events, events[0].at + 10_000, 20).is_empty());

    let ics = calendar::ics("C", "School, \"A\"; B", &events, 0);
    assert!(ics.starts_with("BEGIN:VCALENDAR\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
    assert!(ics.lines().all(|line| line.len() <= 75));
    assert_eq!(ics.matches("BEGIN:VALARM").count(), 4);

    let entries: Vec<_> = statement()
        .entries
        .into_iter()
        .map(|entry| holdback::store::Stored { entry, tx: "ab".into() })
        .collect();
    let view = papers::View { title: "School", names: &|_| None, only: &|_| true };
    let pdf = papers::statement(&snapshot, &entries, &view).unwrap().finish().unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    let certificate = papers::certificate(&snapshot, &entries, 13, &view).unwrap();
    assert!(certificate.lines().iter().any(|line| line == "15.00"));
    assert!(papers::certificate(&snapshot, &entries, 1, &view).is_err());
}

#[test]
fn money_and_dates_are_written_without_rounding() {
    use holdback::text::{date, money};
    assert_eq!(money(10_000_000_000), "1,000.00");
    assert_eq!(money(1), "0.0000001");
    assert_eq!(money(-12_500_000), "-1.25");
    assert_eq!(date(1_798_034_333), "2026-12-23 13:58:53 UTC");
    assert_eq!(date(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(date(1_835_395_200), "2028-02-29 00:00:00 UTC");
}
