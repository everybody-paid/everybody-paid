//! Changes, signatures, the record and the storage lifetime.

use holdback_site::{
    error::Error,
    record,
    types::{Change, Entry, LotStatus, ProposalStatus},
};
use soroban_sdk::{
    testutils::{storage::Instance as _, storage::Persistent as _, Address as _},
    vec, Address, Symbol,
};

use crate::world::*;

#[test]
fn a_later_long_stop_needs_both_and_below_another_lot_the_client() {
    let w = World::new();
    let (_, below) = w.chain();
    let d = doc(&w.e, 0);
    let later = LONG_STOP + 30 * DAY;
    assert_eq!(err(w.site.try_propose(&w.sub, &Change::LongStop(below, LONG_STOP), &d)), Error::BadLotTerms);
    assert_eq!(err(w.site.try_propose(&w.client, &Change::LongStop(below, later), &d)), Error::NotAParty);
    let change = w.site.propose(&w.sub, &Change::LongStop(below, later), &d);
    assert_eq!(err(w.site.try_execute(&change)), Error::TooEarly);
    assert_eq!(err(w.site.try_agree(&w.sub, &change)), Error::WrongStatus);
    assert_eq!(err(w.site.try_agree(&w.subsub, &change)), Error::NotAParty);
    assert_eq!(err(w.site.try_object(&w.main, &change)), Error::WrongStatus);
    w.site.agree(&w.main, &change);
    assert_eq!(err(w.site.try_execute(&change)), Error::TooEarly);
    w.site.agree(&w.client, &change);
    w.site.execute(&change);
    assert_eq!(w.lot(below).terms.long_stop, later);
    assert_eq!(w.site.proposal(&change).status, ProposalStatus::Done);
    assert_eq!(err(w.site.try_execute(&change)), Error::WrongStatus);
}

#[test]
fn a_change_that_comes_after_completion_is_refused() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let change = w.site.propose(&w.main, &Change::Certifier(root, Address::generate(&w.e)), &doc(&w.e, 0));
    w.site.agree(&w.client, &change);
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(err(w.site.try_execute(&change)), Error::WrongStatus);
}

#[test]
fn a_lost_key_is_replaced_by_an_adjudicator_after_the_time_to_object() {
    let w = World::new();
    let (root, below) = w.paid_chain();
    let d = doc(&w.e, 0);
    let (new_main, new_client) = (Address::generate(&w.e), Address::generate(&w.e));
    assert_eq!(
        err(w.site.try_propose(&w.client, &Change::Payee(root, new_main.clone()), &d)),
        Error::NotAParty
    );
    assert_eq!(
        err(w.site.try_propose(&w.judges[0], &Change::Payee(root, w.engineer.clone()), &d)),
        Error::SameParty
    );
    let payee = w.site.propose(&w.judges[0], &Change::Payee(root, new_main.clone()), &d);
    let client = w.site.propose(&w.judges[0], &Change::Client(new_client.clone()), &d);
    // the adjudicator alone is not enough, whatever the time
    w.site.agree(&w.client, &payee);
    w.site.agree(&w.main, &client);
    assert_eq!(err(w.site.try_agree(&w.engineer, &client)), Error::NotAParty);
    w.wait(OBJECT);
    assert_eq!(err(w.site.try_object(&w.main, &payee)), Error::TooLate);
    w.site.execute(&payee);
    w.site.execute(&client);
    // the new main contractor pays the lot below, the old one is out
    assert_eq!(w.lot(below).payer, new_main);
    assert_eq!(w.lot(root).payout, new_main);
    assert_eq!((w.site.client(), w.lot(root).payer), (new_client.clone(), new_client.clone()));
    assert_eq!(w.site.terms().client, w.client);
    let case = w.site.claim(&root, &new_client, &(5 * U), &d);
    w.site.answer(&case, &(5 * U), &d);
    assert_eq!(w.e.auths()[0].0, new_main);
    assert_eq!(w.balance(&new_client), 5 * U);
    w.site.certify(&root, &doc(&w.e, 4));
    assert_eq!(w.balance(&new_main), w.lot(root).released);
    w.check();
}

#[test]
fn the_vault_is_refused() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let change = Change::Vault(root, true);
    assert_eq!(err(w.site.try_propose(&w.main, &change, &doc(&w.e, 0))), Error::VaultOff);
}

/// Each function asks for the signature of exactly the one the interface names.
#[test]
fn the_right_one_signs() {
    let w = World::new();
    let signer = |who: &Address| {
        let auths = w.e.auths();
        assert_eq!(auths.len(), 1);
        assert_eq!(&auths[0].0, who);
    };
    let d = doc(&w.e, 0);
    let root = w.site.offer_lot(&None, &w.lot_terms(&w.main));
    signer(&w.client);
    w.site.accept_lot(&root, &w.main);
    signer(&w.main);
    let below = w.site.offer_lot(&Some(root), &w.lot_terms(&w.sub));
    signer(&w.main);
    w.site.accept_lot(&below, &w.sub);
    signer(&w.sub);
    w.site.approve_lot(&below, &NO_LIMIT);
    signer(&w.client);
    w.site.pay_invoice(&root, &1, &(1_000 * U), &d);
    signer(&w.client);
    w.site.pay_invoice(&below, &1, &(600 * U), &d);
    signer(&w.main);
    w.site.refund(&below, &U, &d);
    signer(&w.sub);
    w.site.set_payout(&below, &w.sub);
    signer(&w.sub);
    let case = w.site.claim(&below, &w.main, &U, &d);
    signer(&w.main);
    w.site.withdraw_claim(&case);
    signer(&w.main);
    let case = w.site.claim(&below, &w.client, &U, &d);
    signer(&w.client);
    w.site.answer(&case, &0, &d);
    signer(&w.sub);
    w.site.decide_claim(&case, &0, &d);
    signer(&w.judges[0]);
    w.site.apply_completion(&below, &d);
    signer(&w.sub);
    w.site.reject(&below, &d);
    signer(&w.engineer);
    let case = w.site.contest_rejection(&below, &d);
    signer(&w.sub);
    w.site.decide_completion(&case, &false, &d);
    signer(&w.judges[0]);
    w.site.certify(&below, &d);
    signer(&w.engineer);
    // nobody signs for what is already due
    w.wait(DEFECTS);
    w.site.release(&below);
    assert_eq!(w.e.auths().len(), 0);
}

#[test]
fn without_a_signature_nothing_moves() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    let case = w.site.claim(&root, &w.client, &U, &doc(&w.e, 8));
    let seq = w.site.site().seq;
    w.e.set_auths(&[]);
    let d = doc(&w.e, 0);
    assert!(w.site.try_offer_lot(&None, &w.lot_terms(&w.main)).is_err());
    assert!(w.site.try_pay_invoice(&root, &2, &U, &d).is_err());
    assert!(w.site.try_certify(&root, &d).is_err());
    assert!(w.site.try_apply_completion(&root, &d).is_err());
    assert!(w.site.try_claim(&root, &w.client, &U, &d).is_err());
    assert!(w.site.try_answer(&case, &0, &d).is_err());
    assert!(w.site.try_withdraw_claim(&case).is_err());
    assert!(w.site.try_refund(&root, &U, &d).is_err());
    assert!(w.site.try_set_payout(&root, &w.sub).is_err());
    assert!(w.site.try_propose(&w.judges[0], &Change::Client(w.sub.clone()), &d).is_err());
    assert_eq!(w.site.site().seq, seq);
}

/// An entry recomputed from its parts gives the tip the contract holds: docs/INTERFACES.md, 1.5.
#[test]
fn the_record_is_a_hash_chain() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let before = w.site.site();
    w.pay(root, 1_000 * U);
    let entry = Entry {
        seq: before.seq + 1,
        at: START,
        kind: Symbol::new(&w.e, "invoice_paid"),
        lot: root,
        by: w.client.clone(),
        amounts: vec![&w.e, 1_000 * U, 950 * U, 50 * U, 0, 50 * U, 1],
        doc: doc(&w.e, 3),
    };
    let expected = w.e.as_contract(&w.site.address, || record::next_tip(&w.e, &before.tip, &entry));
    assert_eq!(w.site.site().tip, expected);
    assert_eq!(w.site.site().seq, before.seq + 1);
}

#[test]
fn every_write_and_a_touch_keep_the_site_alive() {
    let w = World::new();
    let root = w.open(None, &w.main);
    assert_eq!(err(w.site.try_touch(&9)), Error::NoSuchLot);
    w.site.claim(
        &{
            w.pay(root, 1_000 * U);
            root
        },
        &w.client,
        &U,
        &doc(&w.e, 8),
    );
    w.site.touch(&root);
    w.e.as_contract(&w.site.address, || {
        let key = holdback_site::types::Key::Lot(root);
        let wanted = holdback_site::limits::TTL_THRESHOLD;
        assert!(w.e.storage().persistent().get_ttl(&key) >= wanted);
        assert!(w.e.storage().instance().get_ttl() >= wanted);
    });
    assert_eq!(w.lot(root).status, LotStatus::Open);
}
