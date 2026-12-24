//! The largest project the contract allows, on the built wasm and inside the limits of the network,
//! which the test host enforces for every call. Printed: what each of the heaviest calls needs.

use holdback_site::{
    interface::SiteClient,
    limits::{CLIENT_PLACES, MAX_DEPTH, MAX_LOTS, MAX_PAGE, MAX_TITLE_BYTES},
    types::{Change, LotTerms, Terms},
};
use soroban_sdk::{testutils::Address as _, Address, String};

use crate::{costs::SITE_WASM, world::*};

/// The network's limits on one transaction: docs of soroban-sdk 28, `InvocationResourceLimits::mainnet`,
/// a snapshot of 10 July 2026.
const MAX_CODE_BYTES: usize = 131_072;

fn report(w: &World, name: &str) {
    let r = w.e.cost_estimate().resources();
    let fee = w.e.cost_estimate().fee();
    println!(
        "LIMIT {name}: instructions {} memory {} entries_read {} entries_written {} write_bytes {} \
         event_bytes {} fee_stroops {}",
        r.instructions,
        r.mem_bytes,
        r.disk_read_entries + r.memory_read_entries,
        r.write_entries,
        r.write_bytes,
        r.contract_events_size_bytes,
        fee.total
    );
}

fn longest(w: &World) -> String {
    String::from_bytes(&w.e, &[b'x'; MAX_TITLE_BYTES as usize])
}

fn largest_world() -> World {
    let mut w = World::new();
    let third = Address::generate(&w.e);
    let mut terms: Terms = terms(&w.e, &w.client, &w.token.address, &w.judges);
    terms.adjudicators.push_back(third);
    terms.title = longest(&w);
    let id = w.e.register(SITE_WASM, (terms,));
    w.site = SiteClient::new(&w.e, &id);
    report(&w, "constructor");
    w
}

fn lot_of(w: &World, payee: &Address) -> LotTerms {
    LotTerms { label: longest(w), ..w.lot_terms(payee) }
}

/// A chain down to the lowest level, each lot fed from the one above.
fn chain(w: &World) -> std::vec::Vec<u32> {
    let mut ids: std::vec::Vec<u32> = std::vec::Vec::new();
    let payees = [w.main.clone(), w.sub.clone(), w.subsub.clone(), Address::generate(&w.e)];
    w.sac.mint(&payees[3], &(1_000 * U));
    for payee in payees.iter().take(MAX_DEPTH as usize) {
        ids.push(w.open_with(ids.last().copied(), &lot_of(w, payee)));
    }
    ids
}

/// Every place of the site taken: the last lot costs what the first did.
#[test]
fn a_full_site() {
    let w = largest_world();
    let root = w.open_with(None, &lot_of(&w, &w.main));
    let below = lot_of(&w, &w.sub);
    for _ in 1..MAX_LOTS - CLIENT_PLACES {
        w.site.offer_lot(&Some(root), &below);
    }
    assert!(w.site.try_offer_lot(&Some(root), &below).is_err(), "places of the client");
    let own = lot_of(&w, &w.main);
    for _ in 0..CLIENT_PLACES {
        w.site.offer_lot(&None, &own);
    }
    report(&w, "offer_lot, the 1000th");
    assert!(w.site.try_offer_lot(&None, &own).is_err());
    w.pay(root, 1_000 * U);
    report(&w, "a view after 1000 lots");
    assert_eq!(w.site.site().lots, MAX_LOTS);
}

/// A full page of lots, each with every case it can have, each below its own parent.
#[test]
fn the_heaviest_page() {
    let w = largest_world();
    let d = doc(&w.e, 1);
    let pairs = MAX_PAGE / 2;
    for _ in 0..pairs {
        let root = w.open_with(None, &lot_of(&w, &w.main));
        let below = w.open_with(Some(root), &lot_of(&w, &w.sub));
        w.site.pay_invoice(&root, &1, &(1_000 * U), &d);
        w.site.pay_invoice(&below, &1, &(600 * U), &d);
        for lot in [root, below] {
            w.site.claim(&lot, &w.client, &U, &d);
            let payer = w.site.lot(&lot).payer;
            if payer != w.client {
                w.site.claim(&lot, &payer, &U, &d);
            }
            w.site.apply_completion(&lot, &d);
            w.site.reject(&lot, &d);
            w.site.contest_rejection(&lot, &d);
        }
    }
    let page = w.site.lots(&1, &MAX_PAGE);
    report(&w, "lots, a full page with all cases open");
    assert_eq!(page.len(), MAX_PAGE);
}

/// The call that does the most at once: everything that time has decided on a lot with three open
/// cases, below three levels.
#[test]
fn the_heaviest_settlement() {
    let w = largest_world();
    let d = doc(&w.e, 1);
    let ids = chain(&w);
    let [root, second, third, last] = ids[..] else { panic!("four levels") };
    for lot in [root, second, third, last] {
        w.site.pay_invoice(&lot, &1, &(1_000 * U), &d);
        report(&w, "pay_invoice");
    }
    w.site.claim(&last, &w.client, &U, &d);
    let payer = w.site.lot(&last).payer;
    let case = w.site.claim(&last, &payer, &U, &d);
    report(&w, "claim at depth 3");
    w.site.apply_completion(&last, &d);
    w.site.reject(&last, &d);
    w.site.contest_rejection(&last, &d);
    w.site.answer(&case, &(U / 2), &d);
    report(&w, "answer, money goes up");
    let change = w.site.propose(&w.judges[0], &Change::Payee(last, Address::generate(&w.e)), &d);
    report(&w, "propose");
    w.site.agree(&w.client, &change);
    w.wait(OBJECT);
    w.site.execute(&change);
    report(&w, "execute");
    w.wait(LONG_STOP - START + DEFECTS);
    w.site.release(&last);
    report(&w, "release after everything ran out");
    w.site.release(&root);
    report(&w, "release of the top lot");
}

#[test]
fn the_code_fits() {
    let factory: &[u8] = include_bytes!("../../../target/contracts/holdback_factory.wasm");
    println!("LIMIT code bytes: site {} factory {}", SITE_WASM.len(), factory.len());
    assert!(SITE_WASM.len() < MAX_CODE_BYTES && factory.len() < MAX_CODE_BYTES);
}
