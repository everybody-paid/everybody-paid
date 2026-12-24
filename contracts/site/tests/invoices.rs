//! Money in.

use holdback_site::{error::Error, types::LotStatus};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Address;

use crate::world::*;

#[test]
fn an_invoice_is_split_in_one_call() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let before = (w.balance(&w.client), w.balance(&w.main));
    let receipt = w.site.pay_invoice(&root, &1, &(1_000 * U), &doc(&w.e, 3));
    assert_eq!(
        (receipt.net, receipt.holdback, receipt.from_above, receipt.from_payer),
        (950 * U, 50 * U, 0, 50 * U)
    );
    assert_eq!(w.balance(&w.client), before.0 - 1_000 * U);
    assert_eq!(w.balance(&w.main), before.1 + 950 * U);
    assert_eq!(w.balance(&w.site.address), 50 * U);
    w.check();
}

/// The table of docs/DESIGN.md, section 4: one deposit protects two companies.
#[test]
fn the_worked_example() {
    let w = World::new();
    let (root, below) = w.chain();
    w.pay(root, 1_000 * U);
    let (main_before, sub_before) = (w.balance(&w.main), w.balance(&w.sub));
    let receipt = w.site.pay_invoice(&below, &1, &(600 * U), &doc(&w.e, 3));
    assert_eq!((receipt.holdback, receipt.from_above, receipt.from_payer), (30 * U, 30 * U, 0));
    assert_eq!(w.balance(&w.main), main_before - 570 * U);
    assert_eq!(w.balance(&w.sub), sub_before + 570 * U);
    assert_eq!(w.balance(&w.site.address), 50 * U);
    assert_eq!((w.lot(root).held, w.lot(below).held), (20 * U, 30 * U));
    w.check();
}

#[test]
fn what_does_not_suffice_from_above_the_payer_adds() {
    let w = World::new();
    let (root, below) = w.chain();
    w.pay(root, 1_000 * U);
    // 5 percent of 1,000 is 50, but the main contractor has to keep 20 percent of his 50 free
    let receipt = w.site.pay_invoice(&below, &1, &(1_000 * U), &doc(&w.e, 3));
    assert_eq!((receipt.from_above, receipt.from_payer), (40 * U, 10 * U));
    assert_eq!((w.lot(root).held, w.lot(below).held), (10 * U, 50 * U));
    w.check();
}

#[test]
fn invoices_are_numbered_and_positive() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let d = doc(&w.e, 3);
    w.pay(root, 1_000 * U);
    for wrong in [0, 1, 3, u32::MAX] {
        assert_eq!(err(w.site.try_pay_invoice(&root, &wrong, &U, &d)), Error::WrongInvoiceNumber);
    }
    assert_eq!(err(w.site.try_pay_invoice(&root, &2, &0, &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_pay_invoice(&root, &2, &-U, &d)), Error::BadAmount);
    assert_eq!(err(w.site.try_pay_invoice(&root, &2, &i128::MAX, &d)), Error::BadAmount);
    // 5 percent of 19 smallest units rounds down to nothing
    assert_eq!(err(w.site.try_pay_invoice(&root, &2, &19, &d)), Error::AmountTooSmall);
    assert_eq!(w.site.pay_invoice(&root, &2, &39, &d).holdback, 1);
}

#[test]
fn an_unapproved_lot_is_not_fed_from_above() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let below = w.site.offer_lot(&Some(root), &w.lot_terms(&w.sub));
    w.site.accept_lot(&below, &w.sub);
    let receipt = w.site.pay_invoice(&below, &1, &(600 * U), &doc(&w.e, 3));
    assert_eq!((receipt.from_above, receipt.from_payer), (0, 30 * U));
    assert_eq!(w.lot(root).held, 50 * U);
    w.check();
}

#[test]
fn after_completion_only_the_second_part_is_held_back_and_after_the_end_nothing_is_paid_here() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.site.certify(&root, &doc(&w.e, 4));
    let receipt = w.site.pay_invoice(&root, &2, &(1_000 * U), &doc(&w.e, 3));
    assert_eq!(receipt.holdback, 25 * U);
    w.check();
    w.wait(DEFECTS);
    assert_eq!(err(w.site.try_pay_invoice(&root, &3, &U, &doc(&w.e, 3))), Error::TooLate);
    w.site.release(&root);
    assert_eq!(w.lot(root).status, LotStatus::Closed);
    assert_eq!(err(w.site.try_pay_invoice(&root, &3, &U, &doc(&w.e, 3))), Error::TooLate);
    assert_eq!(w.balance(&w.site.address), 0);
}

#[test]
fn a_payer_without_the_money_pays_nothing() {
    let w = World::new();
    let poor = Address::generate(&w.e);
    let root = w.open(None, &w.main);
    let below = w.open(Some(root), &w.sub);
    w.sac.mint(&poor, &U);
    let balance = w.balance(&w.main);
    w.token.transfer(&w.main, &poor, &balance);
    assert!(w.site.try_pay_invoice(&below, &1, &(600 * U), &doc(&w.e, 3)).is_err());
    assert_eq!(w.lot(below).invoices, 0);
    w.check();
}
