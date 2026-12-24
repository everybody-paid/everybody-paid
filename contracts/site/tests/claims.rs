//! Claims: who may make one, what an answer and a decision move, and where money goes back to.

use holdback_site::{
    error::Error,
    types::{CaseStatus, LotStatus},
};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Address;

use crate::world::*;

#[test]
fn only_the_client_and_the_direct_payer_claim_and_one_at_a_time() {
    let w = World::new();
    let (root, below) = w.paid_chain();
    let third = w.open(Some(below), &w.subsub);
    w.pay(third, 100 * U);
    let d = doc(&w.e, 8);
    let stranger = Address::generate(&w.e);
    for who in [&stranger, &w.subsub, &w.engineer, &w.judges[0]] {
        assert_eq!(err(w.site.try_claim(&below, who, &U, &d)), Error::NotAParty);
    }
    // the main contractor is not the direct payer of the third level, the client is always a party
    assert_eq!(err(w.site.try_claim(&third, &w.main, &U, &d)), Error::NotAParty);
    assert_eq!(err(w.site.try_claim(&below, &w.sub, &U, &d)), Error::NotAParty);
    assert_eq!(err(w.site.try_claim(&root, &w.client, &0, &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_claim(&below, &w.main, &(31 * U), &d)), Error::MoreThanHeld);
    w.site.claim(&below, &w.main, &U, &d);
    assert_eq!(err(w.site.try_claim(&below, &w.main, &U, &d)), Error::CaseAlreadyOpen);
    w.site.claim(&below, &w.client, &U, &d);
    assert_eq!(err(w.site.try_claim(&below, &w.client, &U, &d)), Error::CaseAlreadyOpen);
    w.check();
}

#[test]
fn an_answer_in_part_sends_the_accepted_part_back_at_once() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let case = w.site.claim(&root, &w.client, &(30 * U), &doc(&w.e, 8));
    let d = doc(&w.e, 9);
    assert_eq!(err(w.site.try_answer(&case, &-1, &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_answer(&case, &(31 * U), &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_decide_claim(&case, &0, &d)), Error::WrongStatus);
    let before = w.balance(&w.client);
    w.site.answer(&case, &(10 * U), &d);
    assert_eq!(w.balance(&w.client), before + 10 * U);
    let open = w.site.case(&case);
    assert_eq!((open.status, open.amount, open.awarded), (CaseStatus::Contested, 20 * U, 10 * U));
    assert_eq!(err(w.site.try_answer(&case, &0, &d)), Error::TooLate);
    assert_eq!(err(w.site.try_decide_claim(&case, &(21 * U), &d)), Error::BadAmount);
    w.site.decide_claim(&case, &(5 * U), &d);
    assert_eq!(w.balance(&w.client), before + 15 * U);
    let lot = w.lot(root);
    assert_eq!((lot.held, lot.reserved, lot.awarded), (35 * U, 0, 15 * U));
    assert_eq!(w.site.case(&case).status, CaseStatus::Settled);
    assert_eq!(err(w.site.try_decide_claim(&case, &0, &d)), Error::WrongStatus);
    assert_eq!(err(w.site.try_withdraw_claim(&case)), Error::WrongStatus);
    assert_eq!(err(w.site.try_answer(&case, &0, &d)), Error::WrongStatus);
    w.check();
}

#[test]
fn a_full_answer_or_a_withdrawal_ends_the_claim() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let first = w.site.claim(&root, &w.client, &(10 * U), &doc(&w.e, 8));
    w.site.answer(&first, &(10 * U), &doc(&w.e, 9));
    assert_eq!(w.site.case(&first).status, CaseStatus::Settled);
    let second = w.site.claim(&root, &w.client, &(40 * U), &doc(&w.e, 8));
    w.site.withdraw_claim(&second);
    assert_eq!(w.site.case(&second).status, CaseStatus::Withdrawn);
    assert_eq!((w.lot(root).held, w.lot(root).reserved), (40 * U, 0));
    w.check();
}

/// Silence never takes money: an unanswered claim goes to the adjudicators, one after the other,
/// and falls away when all of them stay silent.
#[test]
fn silence_never_takes_money() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let client = w.balance(&w.client);
    let case = w.site.claim(&root, &w.client, &(30 * U), &doc(&w.e, 8));
    w.wait(ANSWER);
    let open = w.site.case(&case);
    assert_eq!((open.status, open.contested_at), (CaseStatus::Contested, START + ANSWER));
    w.wait(2 * DECIDE - 1);
    assert_eq!(w.site.case(&case).status, CaseStatus::Contested);
    w.wait(1);
    assert_eq!(w.site.case(&case).status, CaseStatus::Lapsed);
    assert_eq!(err(w.site.try_decide_claim(&case, &(30 * U), &doc(&w.e, 9))), Error::WrongStatus);
    assert_eq!((w.lot(root).held, w.lot(root).reserved), (50 * U, 0));
    assert_eq!(w.balance(&w.client), client);
    w.check();
}

#[test]
fn the_adjudicators_take_turns() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let case = w.site.claim(&root, &w.client, &(30 * U), &doc(&w.e, 8));
    w.site.answer(&case, &0, &doc(&w.e, 9));
    w.wait(DECIDE);
    w.site.decide_claim(&case, &0, &doc(&w.e, 9));
    assert_eq!(w.e.auths()[0].0, w.judges[1]);
    w.check();
}

/// What had come from above goes back up into the account, not into the main contractor's pocket.
#[test]
fn a_main_contractors_award_goes_up_into_the_account() {
    let w = World::new();
    let (root, below) = w.paid_chain();
    let main = w.balance(&w.main);
    let case = w.site.claim(&below, &w.main, &(30 * U), &doc(&w.e, 8));
    w.site.answer(&case, &(30 * U), &doc(&w.e, 9));
    assert_eq!(w.balance(&w.main), main);
    assert_eq!((w.lot(root).held, w.lot(root).passed_down), (50 * U, 0));
    assert_eq!((w.lot(below).held, w.lot(below).returned_above), (0, 30 * U));
    w.check();
}

#[test]
fn once_the_main_contractors_own_lot_is_over_the_award_is_his() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let mut terms = w.lot_terms(&w.sub);
    terms.long_stop = START + 1_500 * DAY;
    let below = w.open_with(Some(root), &terms);
    w.pay(root, 1_000 * U);
    w.pay(below, 600 * U);
    w.site.certify(&root, &doc(&w.e, 4));
    w.wait(DEFECTS);
    let main = w.balance(&w.main);
    let case = w.site.claim(&below, &w.main, &(30 * U), &doc(&w.e, 8));
    w.site.answer(&case, &(30 * U), &doc(&w.e, 9));
    assert_eq!(w.balance(&w.main), main + 30 * U);
    w.check();
}

#[test]
fn the_clients_claim_on_a_subcontractor_is_paid_to_the_client() {
    let w = World::new();
    let (root, below) = w.paid_chain();
    let client = w.balance(&w.client);
    let case = w.site.claim(&below, &w.client, &(12 * U), &doc(&w.e, 8));
    w.site.answer(&case, &(12 * U), &doc(&w.e, 9));
    assert_eq!(w.balance(&w.client), client + 12 * U);
    assert_eq!(w.lot(root).held, 20 * U);
    w.check();
}

#[test]
fn freed_money_is_split_as_if_there_had_been_no_claim() {
    // claimed before completion: the certificate could not pay the first part of it
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let case = w.site.claim(&root, &w.client, &(20 * U), &doc(&w.e, 8));
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(w.lot(root).released, 15 * U);
    w.site.withdraw_claim(&case);
    assert_eq!((w.lot(root).due, w.lot(root).held), (10 * U, 25 * U));
    w.check();
    // claimed after completion: the first part was paid without it
    let case = w.site.claim(&root, &w.client, &(20 * U), &doc(&w.e, 8));
    w.site.withdraw_claim(&case);
    assert_eq!((w.lot(root).due, w.lot(root).held), (10 * U, 25 * U));
    // freed after the end: everything is due
    w.wait(DEFECTS - 1);
    let case = w.site.claim(&root, &w.client, &(20 * U), &doc(&w.e, 8));
    w.wait(1);
    w.site.withdraw_claim(&case);
    assert_eq!((w.lot(root).due, w.lot(root).held, w.lot(root).reserved), (35 * U, 0, 0));
    w.check();
}

#[test]
fn no_claim_after_the_defects_period() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.site.certify(&root, &doc(&w.e, 4));
    w.wait(DEFECTS);
    assert_eq!(err(w.site.try_claim(&root, &w.client, &U, &doc(&w.e, 8))), Error::TooLate);
    w.site.release(&root);
    assert_eq!(w.lot(root).status, LotStatus::Closed);
    assert_eq!(err(w.site.try_claim(&root, &w.client, &U, &doc(&w.e, 8))), Error::TooLate);
}

#[test]
fn a_refund_goes_the_same_way_as_an_award() {
    let w = World::new();
    let (root, below) = w.paid_chain();
    let d = doc(&w.e, 9);
    assert_eq!(err(w.site.try_refund(&below, &0, &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_refund(&below, &(31 * U), &d)), Error::MoreThanHeld);
    w.site.refund(&below, &(5 * U), &d);
    assert_eq!((w.lot(root).held, w.lot(below).held), (25 * U, 25 * U));
    let client = w.balance(&w.client);
    w.site.refund(&root, &(25 * U), &d);
    assert_eq!(w.balance(&w.client), client + 25 * U);
    w.check();
}
