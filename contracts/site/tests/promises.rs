//! The promises of the README, each written as an attack that has to fail. The first four were found by
//! an outside reading of commit 8e2736e and carried out on testnet against it.

use holdback_site::types::Change;
use soroban_sdk::{testutils::Address as _, Address};

use crate::world::*;

/// S1: one adjudicator and a second address of his own must not be able to take the account.
#[test]
fn one_adjudicator_cannot_make_himself_the_client() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let friend = Address::generate(&w.e);
    let d = doc(&w.e, 0);
    let change = w.site.propose(&w.judges[0], &Change::Client(friend.clone()), &d);
    w.wait(OBJECT);
    assert!(w.site.try_execute(&change).is_err(), "no company has signed this");

    // even with a company that signs, the one who proposed cannot award to the new client
    let _ = w.site.try_agree(&w.main, &change);
    w.site.execute(&change);
    let case = w.site.claim(&root, &friend, &(50 * U), &d);
    w.wait(ANSWER);
    assert!(w.site.try_decide_claim(&case, &(50 * U), &d).is_ok() == false);
    assert_eq!(w.balance(&friend), 0);
}

/// S1, the other way in: one adjudicator cannot give a payee's address to a friend either.
#[test]
fn one_adjudicator_cannot_replace_a_payee_alone() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let friend = Address::generate(&w.e);
    let change = w.site.propose(&w.judges[0], &Change::Payee(root, friend), &doc(&w.e, 0));
    w.wait(OBJECT);
    assert!(w.site.try_execute(&change).is_err(), "the payer has not signed this");
}

/// S2: after completion the main contractor's own share cannot be passed to a friend.
#[test]
fn the_own_share_survives_completion() {
    let w = World::new();
    let friend = Address::generate(&w.e);
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let below = w.open(Some(root), &friend);
    w.site.certify(&root, &doc(&w.e, 4));
    w.pay(below, 10_000 * U);
    assert_eq!(w.lot(below).from_above, 0);
    assert_eq!(w.lot(root).held, 25 * U);
}

/// S2, before completion: what is kept of the own share is counted on what is still there.
#[test]
fn the_own_share_is_counted_on_what_is_still_there() {
    let w = World::new();
    let friend = Address::generate(&w.e);
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let case = w.site.claim(&root, &w.client, &(25 * U), &doc(&w.e, 8));
    w.site.answer(&case, &(25 * U), &doc(&w.e, 9));
    let below = w.open(Some(root), &friend);
    w.pay(below, 10_000 * U);
    assert_eq!(w.lot(root).held, 5 * U);
}

/// S3: an older proposal does not undo a newer one.
#[test]
fn a_newer_proposal_ends_the_older_one() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let d = doc(&w.e, 0);
    let (slip, right) = (Address::generate(&w.e), Address::generate(&w.e));
    let old = w.site.propose(&w.judges[0], &Change::Payee(root, slip), &d);
    let new = w.site.propose(&w.judges[0], &Change::Payee(root, right.clone()), &d);
    let _ = w.site.try_agree(&w.client, &new);
    w.wait(OBJECT);
    w.site.execute(&new);
    assert!(w.site.try_execute(&old).is_err());
    assert_eq!(w.lot(root).terms.payee, right);
}

/// S3: and a proposal that nobody carried out does not wait for ever.
#[test]
fn a_proposal_runs_out() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let change = w.site.propose(&w.judges[0], &Change::Payee(root, Address::generate(&w.e)), &doc(&w.e, 0));
    let _ = w.site.try_agree(&w.client, &change);
    w.wait(2 * OBJECT);
    assert!(w.site.try_execute(&change).is_err());
}

/// S4: the client claims nothing from a lot he never approved.
#[test]
fn the_client_has_no_claim_on_a_lot_he_did_not_approve() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let below = w.site.offer_lot(&Some(root), &w.lot_terms(&w.sub));
    w.site.accept_lot(&below, &w.sub);
    w.pay(below, 100 * U);
    assert!(w.site.try_claim(&below, &w.client, &(5 * U), &doc(&w.e, 8)).is_err());
}

/// S4: and on an approved one only what came down from above, not the payer's own money.
#[test]
fn the_client_reaches_only_what_came_from_above() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let below = w.open(Some(root), &w.sub);
    w.pay(below, 100 * U);
    assert_eq!(w.lot(below).paid_in, 5 * U);
    assert!(w.site.try_claim(&below, &w.client, &(5 * U), &doc(&w.e, 8)).is_err());
}

/// S6: offers below cannot use up the places the client needs.
#[test]
fn offers_below_leave_room_for_the_client() {
    let w = World::new();
    w.e.cost_estimate().budget().reset_unlimited();
    let root = w.open(None, &w.main);
    let terms = w.lot_terms(&w.sub);
    let mut refused = false;
    for _ in 0..1_000 {
        if w.site.try_offer_lot(&Some(root), &terms).is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused);
    assert!(w.site.try_offer_lot(&None, &w.lot_terms(&w.main)).is_ok());
}

/// A new client is a new key of the client, never a company of the site. Otherwise one adjudicator and
/// the main contractor make the contractor his own client, who then claims and accepts for both sides.
#[test]
fn a_company_of_the_site_cannot_become_its_client() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let d = doc(&w.e, 0);
    assert!(w.site.try_propose(&w.judges[0], &Change::Client(w.main.clone()), &d).is_err());
}

/// The same from the other end: an offer that waited while its payee became the client cannot be taken.
#[test]
fn the_client_cannot_accept_a_lot_as_payee() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let waiting = w.site.offer_lot(&Some(root), &w.lot_terms(&w.sub));
    let d = doc(&w.e, 0);
    let change = w.site.propose(&w.judges[0], &Change::Client(w.sub.clone()), &d);
    w.site.agree(&w.main, &change);
    w.wait(OBJECT);
    w.site.execute(&change);
    assert!(w.site.try_accept_lot(&waiting, &w.sub).is_err());
}
