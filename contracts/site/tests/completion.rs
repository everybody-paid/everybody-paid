//! Certificates, silence, dates and release.

use holdback_site::{
    error::Error,
    types::{CaseStatus, LotStatus},
};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Address;

use crate::world::*;

fn paid() -> (World, u32) {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    (w, root)
}

#[test]
fn a_certificate_releases_the_first_part_at_once_and_the_rest_after_the_defects_period() {
    let (w, root) = paid();
    let before = w.balance(&w.main);
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(w.balance(&w.main), before + 25 * U);
    let lot = w.lot(root);
    assert_eq!((lot.status, lot.completed_at, lot.defects_end), (LotStatus::Defects, START, START + DEFECTS));
    assert_eq!(err(w.site.try_certify(&root, &doc(&w.e, 4))), Error::WrongStatus);
    assert_eq!(err(w.site.try_apply_completion(&root, &doc(&w.e, 4))), Error::WrongStatus);
    assert_eq!(err(w.site.try_release(&root)), Error::NothingDue);

    w.wait(DEFECTS - 1);
    assert_eq!(err(w.site.try_release(&root)), Error::NothingDue);
    w.wait(1);
    assert_eq!(w.site.release(&root), 25 * U);
    assert_eq!(w.balance(&w.main), before + 50 * U);
    assert_eq!(w.lot(root).status, LotStatus::Closed);
    assert_eq!(err(w.site.try_release(&root)), Error::NothingDue);
    w.check();
}

#[test]
fn silence_of_the_certifier_counts_as_the_certificate_on_the_day_it_ran_out() {
    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(CERTIFY - 1);
    assert_eq!(w.lot(root).status, LotStatus::Applied);
    assert_eq!(err(w.site.try_release(&root)), Error::NothingDue);
    // nobody calls for twelve days more: the defects period has still started on day 28
    w.wait(1 + 12 * DAY);
    let shown = w.lot(root);
    assert_eq!((shown.status, shown.completed_at), (LotStatus::Defects, START + CERTIFY));
    assert_eq!(err(w.site.try_reject(&root, &doc(&w.e, 5))), Error::TooLate);
    assert_eq!(w.site.release(&root), 25 * U);
    assert_eq!(w.lot(root).defects_end, START + CERTIFY + DEFECTS);
    w.check();
}

#[test]
fn a_rejection_in_time_stops_the_silence_rule_and_the_long_stop_ends_it_anyway() {
    let (w, root) = paid();
    assert_eq!(err(w.site.try_reject(&root, &doc(&w.e, 5))), Error::WrongStatus);
    assert_eq!(err(w.site.try_contest_rejection(&root, &doc(&w.e, 5))), Error::WrongStatus);
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(CERTIFY - 1);
    w.site.reject(&root, &doc(&w.e, 5));
    w.wait(100 * DAY);
    assert_eq!(w.lot(root).status, LotStatus::Open);
    w.wait(LONG_STOP - w.now());
    assert_eq!(w.site.release(&root), 25 * U);
    assert_eq!(w.lot(root).completed_at, LONG_STOP);
    w.check();
}

#[test]
fn of_silence_and_long_stop_the_earlier_date_counts() {
    let (w, root) = paid();
    w.wait(LONG_STOP - START - DAY);
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(60 * DAY);
    assert_eq!(w.lot(root).completed_at, LONG_STOP);

    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(2_000 * DAY);
    assert_eq!(w.lot(root).completed_at, START + CERTIFY);
    // long after everything: one release takes all
    assert_eq!(w.site.release(&root), 50 * U);
    assert_eq!(w.lot(root).status, LotStatus::Closed);
    w.check();
}

#[test]
fn a_contested_rejection_goes_to_the_adjudicator_who_may_say_yes() {
    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.site.reject(&root, &doc(&w.e, 5));
    let case = w.site.contest_rejection(&root, &doc(&w.e, 6));
    assert_eq!(err(w.site.try_contest_rejection(&root, &doc(&w.e, 6))), Error::CaseAlreadyOpen);
    // a question about completion is not a claim
    assert_eq!(err(w.site.try_answer(&case, &0, &doc(&w.e, 0))), Error::WrongStatus);
    assert_eq!(err(w.site.try_decide_claim(&case, &0, &doc(&w.e, 0))), Error::WrongStatus);
    let before = w.balance(&w.main);
    w.site.decide_completion(&case, &true, &doc(&w.e, 7));
    assert_eq!(w.balance(&w.main), before + 25 * U);
    assert_eq!(w.site.case(&case).status, CaseStatus::Settled);
    assert_eq!(err(w.site.try_decide_completion(&case, &true, &doc(&w.e, 7))), Error::WrongStatus);
    w.check();
}

#[test]
fn an_adjudicator_may_say_no_and_the_lot_stays_open() {
    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.site.reject(&root, &doc(&w.e, 5));
    let case = w.site.contest_rejection(&root, &doc(&w.e, 6));
    w.site.decide_completion(&case, &false, &doc(&w.e, 7));
    let lot = w.lot(root);
    assert_eq!((lot.status, lot.held, lot.open_cases.len()), (LotStatus::Open, 50 * U, 0));
    w.check();
}

#[test]
fn a_question_no_adjudicator_answers_falls_away() {
    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.site.reject(&root, &doc(&w.e, 5));
    let case = w.site.contest_rejection(&root, &doc(&w.e, 6));
    w.wait(2 * DECIDE);
    assert_eq!(w.site.case(&case).status, CaseStatus::Lapsed);
    assert_eq!(err(w.site.try_decide_completion(&case, &true, &doc(&w.e, 7))), Error::WrongStatus);
    assert_eq!(w.lot(root).status, LotStatus::Open);
}

#[test]
fn a_certificate_settles_an_open_question_about_completion() {
    let (w, root) = paid();
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.site.reject(&root, &doc(&w.e, 5));
    let case = w.site.contest_rejection(&root, &doc(&w.e, 6));
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(w.site.case(&case).status, CaseStatus::Settled);
    assert_eq!(w.lot(root).open_cases.len(), 0);
}

#[test]
fn a_token_that_refuses_the_payee_does_not_undo_the_certificate() {
    let (w, root) = paid();
    w.sac.set_authorized(&w.main, &false);
    w.site.certify(&root, &doc(&w.e, 4));
    let lot = w.lot(root);
    assert_eq!((lot.status, lot.due, lot.released), (LotStatus::Defects, 25 * U, 0));
    w.check();
    // release on its own fails with the token's error and changes nothing
    assert!(w.site.try_release(&root).is_err());
    assert_eq!(w.lot(root).due, 25 * U);
    // no claim can reach money that is due
    assert_eq!(err(w.site.try_claim(&root, &w.client, &(26 * U), &doc(&w.e, 0))), Error::MoreThanHeld);
    let elsewhere = Address::generate(&w.e);
    w.site.set_payout(&root, &elsewhere);
    assert_eq!(err(w.site.try_set_payout(&root, &w.site.address)), Error::BadLotTerms);
    assert_eq!(w.site.release(&root), 25 * U);
    assert_eq!(w.balance(&elsewhere), 25 * U);
    w.check();
}

#[test]
fn a_release_that_only_writes_down_what_time_did_returns_zero() {
    let w = World::new();
    let mut terms = w.lot_terms(&w.main);
    terms.first_bps = 0;
    let root = w.open_with(None, &terms);
    w.pay(root, 1_000 * U);
    w.site.apply_completion(&root, &doc(&w.e, 4));
    w.wait(CERTIFY);
    let seq = w.site.site().seq;
    assert_eq!(w.site.release(&root), 0);
    assert_eq!(w.site.site().seq, seq + 1);
    assert_eq!(err(w.site.try_release(&root)), Error::NothingDue);
}

#[test]
fn reading_shows_the_settled_state_and_writes_nothing() {
    let (w, root) = paid();
    let state = w.site.site();
    w.wait(3_000 * DAY);
    assert_eq!(w.lot(root).status, LotStatus::Defects);
    assert_eq!(w.lot(root).due, 50 * U);
    assert_eq!(w.site.lots(&1, &5).get_unchecked(0).due, 50 * U);
    assert_eq!(w.site.site(), state);
}

#[test]
fn the_last_day_is_known_from_the_start() {
    let (w, root) = paid();
    let after = DEFECTS + ANSWER + 2 * DECIDE;
    assert_eq!(w.site.last_day(&root), LONG_STOP + after);
    w.wait(10 * DAY);
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(w.site.last_day(&root), START + 10 * DAY + after);
    // the latest possible claim, on the last second of the defects period
    w.wait(DEFECTS - 1);
    w.site.claim(&root, &w.client, &(25 * U), &doc(&w.e, 8));
    w.wait(w.site.last_day(&root) - w.now());
    assert_eq!(w.site.release(&root), 25 * U);
    let lot = w.lot(root);
    assert_eq!((lot.held, lot.reserved, lot.status), (0, 0, LotStatus::Closed));
    w.check();
}
