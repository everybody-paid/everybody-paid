//! The table of docs/DESIGN.md, section 7, one by one. "What remains" is shown too.

use holdback_factory::{Factory, FactoryClient};
use holdback_site::{error::Error, interface::SiteClient, types::Change};
use soroban_sdk::{testutils::Address as _, Address, BytesN, Vec};

use crate::world::*;

/// A main contractor invents a friendly subcontractor to get at the client's security.
#[test]
fn sham_subcontractor() {
    let w = World::new();
    let friend = Address::generate(&w.e);
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);

    // lock 1: with his own "engineer" the client's money cannot move down
    let mut own = w.lot_terms(&friend);
    own.certifier = Address::generate(&w.e);
    let sham = w.site.offer_lot(&Some(root), &own);
    w.site.accept_lot(&sham, &friend);
    assert_eq!(err(w.site.try_approve_lot(&sham, &NO_LIMIT)), Error::CertifierNotShared);
    w.site.pay_invoice(&sham, &1, &(800 * U), &doc(&w.e, 3));
    assert_eq!(w.lot(sham).from_above, 0);
    assert_eq!(w.lot(root).held, 50 * U);

    // lock 2: without the client's approval nothing moves either
    let second = w.site.offer_lot(&Some(root), &w.lot_terms(&friend));
    w.site.accept_lot(&second, &friend);
    w.site.pay_invoice(&second, &1, &(800 * U), &doc(&w.e, 3));
    assert_eq!(w.lot(second).from_above, 0);

    // lock 3: approved, the friend still cannot turn it into money for the main contractor
    w.site.approve_lot(&second, &NO_LIMIT);
    w.site.pay_invoice(&second, &2, &(800 * U), &doc(&w.e, 3));
    let main = w.balance(&w.main);
    let held = w.lot(second).held;
    w.site.refund(&second, &held, &doc(&w.e, 9));
    assert!(w.balance(&w.main) - main <= w.lot(second).paid_in);
    assert_eq!(w.lot(root).held, 50 * U);
    w.check();
}

/// The lock of the shared certifier holds for every payment, not only when the lot was approved.
#[test]
fn a_new_certifier_above_closes_the_way_down() {
    let w = World::new();
    let (root, below) = w.chain();
    w.pay(root, 1_000 * U);
    let next = Address::generate(&w.e);
    let change = w.site.propose(&w.client, &Change::Certifier(root, next), &doc(&w.e, 0));
    w.site.agree(&w.main, &change);
    w.site.execute(&change);
    w.site.pay_invoice(&below, &1, &(600 * U), &doc(&w.e, 3));
    assert_eq!(w.lot(below).from_above, 0);
    w.check();
}

#[test]
fn a_new_certifier_gets_the_whole_period_for_a_waiting_report() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(CERTIFY - DAY);
    let next = Address::generate(&w.e);
    let change = w.site.propose(&w.main, &Change::Certifier(root, next), &doc(&w.e, 0));
    w.site.agree(&w.client, &change);
    w.site.execute(&change);
    w.wait(2 * DAY);
    assert_eq!(w.lot(root).completed_at, 0);
    w.wait(CERTIFY);
    assert_eq!(w.lot(root).completed_at, START + CERTIFY - DAY + CERTIFY);
}

/// A client claims without reason: only the claimed sum waits, and never beyond the last day.
#[test]
fn a_claim_only_delays() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.site.certify(&root, &doc(&w.e, 4));
    w.wait(DEFECTS - 1);
    w.site.claim(&root, &w.client, &(10 * U), &doc(&w.e, 8));
    w.wait(1);
    assert_eq!(w.site.release(&root), 15 * U);
    w.wait(ANSWER + 2 * DECIDE);
    assert_eq!(w.site.release(&root), 10 * U);
    assert!(w.now() <= w.site.last_day(&root));
    w.check();
}

/// The certifier sleeps through a false report of completion. The first part is gone, what is still
/// held can be claimed until the end of the defects period.
#[test]
fn a_sleeping_certifier_costs_the_first_part_only() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(CERTIFY + 100 * DAY);
    w.site.claim(&root, &w.client, &(25 * U), &doc(&w.e, 8));
    let lot = w.lot(root);
    assert_eq!((lot.due, lot.reserved, lot.held), (25 * U, 25 * U, 0));
}

/// An adjudicator, honest or not, never awards more than was claimed and never touches due money.
#[test]
fn an_adjudicator_is_bounded_by_the_claim() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.sac.set_authorized(&w.main, &false);
    w.site.certify(&root, &doc(&w.e, 4));
    let case = w.site.claim(&root, &w.client, &(10 * U), &doc(&w.e, 8));
    w.site.answer(&case, &0, &doc(&w.e, 9));
    assert_eq!(err(w.site.try_decide_claim(&case, &(10 * U + 1), &doc(&w.e, 9))), Error::BadAmount);
    w.site.decide_claim(&case, &(10 * U), &doc(&w.e, 9));
    assert_eq!(w.lot(root).due, 25 * U);
}

/// An adjudicator tries to take over a payee's address: the old address says no.
#[test]
fn a_takeover_of_an_address_can_be_refused() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let thief = Address::generate(&w.e);
    let d = doc(&w.e, 0);
    let change = w.site.propose(&w.judges[1], &Change::Payee(root, thief.clone()), &d);
    assert_eq!(err(w.site.try_execute(&change)), Error::TooEarly);
    assert_eq!(err(w.site.try_object(&w.client, &change)), Error::NotAParty);
    w.wait(OBJECT - 1);
    w.site.object(&w.main, &change);
    w.wait(DAY);
    assert_eq!(err(w.site.try_execute(&change)), Error::WrongStatus);
    assert_eq!(w.lot(root).terms.payee, w.main);
}

/// Only the factory's code and the factory's tokens count as a site.
#[test]
fn a_fake_site_or_a_fake_dollar_is_not_a_site() {
    let w = World::new();
    let wasm = w.e.deployer().upload_contract_wasm(crate::costs::SITE_WASM);
    let tokens = Vec::from_array(&w.e, [w.token.address.clone()]);
    let factory = FactoryClient::new(&w.e, &w.e.register(Factory, (wasm.clone(), tokens.clone())));
    assert_eq!((factory.site_wasm(), factory.tokens()), (wasm, tokens));

    let good = terms(&w.e, &w.client, &w.token.address, &w.judges);
    let salt = BytesN::from_array(&w.e, &[7; 32]);
    let site = factory.open(&salt, &good);
    // the client signs, and the address cannot be taken by anybody else
    assert_eq!(w.e.auths()[0].0, w.client);
    assert!(factory.is_site(&site));
    assert!(!factory.is_site(&w.site.address));
    assert_eq!(SiteClient::new(&w.e, &site).client(), w.client);
    assert!(factory.try_open(&salt, &good).is_err());

    let fake = w.e.register_stellar_asset_contract_v2(Address::generate(&w.e)).address();
    let mut bad = good.clone();
    bad.token = fake;
    assert_eq!(err(factory.try_open(&salt, &bad)), Error::BadTerms);
    let mut bad = good.clone();
    bad.periods.certify = 0;
    assert_eq!(err(factory.try_open(&salt, &bad)), Error::BadTerms);
    let mut bad = good;
    bad.vault = Some(Address::generate(&w.e));
    assert_eq!(err(factory.try_open(&salt, &bad)), Error::VaultOff);
}
