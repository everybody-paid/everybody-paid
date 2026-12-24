//! Opening a site, and contracts on it: every state and every forbidden step.

use holdback_site::{
    error::Error,
    types::{LotStatus, Terms},
    Site,
};
use soroban_sdk::{testutils::Address as _, Address, String, Vec};

use crate::world::*;

fn refused(change: impl FnOnce(&World, &mut Terms)) {
    let w = World::new();
    let mut t = terms(&w.e, &w.client, &w.token.address, &w.judges);
    change(&w, &mut t);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.e.register(Site, (t,))));
    assert!(result.is_err());
}

#[test]
fn terms_that_are_not_sound_open_nothing() {
    refused(|w, t| t.adjudicators = Vec::new(&w.e));
    refused(|w, t| {
        t.adjudicators = Vec::from_array(&w.e, core::array::from_fn::<_, 4, _>(|_| Address::generate(&w.e)))
    });
    refused(|w, t| t.adjudicators.push_back(w.client.clone()));
    refused(|w, t| t.adjudicators.push_back(w.judges[0].clone()));
    refused(|w, t| t.title = String::from_str(&w.e, ""));
    refused(|_, t| t.min_own_bps = 10_001);
    refused(|_, t| t.periods.certify = 0);
    refused(|_, t| t.periods.answer = 91 * DAY);
    refused(|_, t| t.periods.decide = 0);
    refused(|_, t| t.periods.object = 0);
    refused(|w, t| t.vault = Some(Address::generate(&w.e)));
}

#[test]
fn a_new_site_is_empty_and_its_record_has_begun() {
    let w = World::new();
    let state = w.site.site();
    assert_eq!((state.lots, state.cases, state.changes, state.seq, state.owed), (0, 0, 0, 1, 0));
    assert_eq!(w.site.client(), w.client);
    assert_eq!(w.site.terms().client, w.client);
    assert_eq!(err(w.site.try_lot(&1)), Error::NoSuchLot);
    assert_eq!(err(w.site.try_case(&1)), Error::NoSuchCase);
    assert_eq!(err(w.site.try_proposal(&1)), Error::NoSuchChange);
    assert_eq!(w.site.health().in_account, 0);
}

#[test]
fn an_offer_has_to_be_sound() {
    let w = World::new();
    let good = w.lot_terms(&w.main);
    let cases: &[(&dyn Fn(&mut holdback_site::types::LotTerms), Error)] = &[
        (&|t| t.payee = w.client.clone(), Error::SameParty),
        (&|t| t.certifier = w.client.clone(), Error::SameParty),
        (&|t| t.certifier = w.main.clone(), Error::SameParty),
        (&|t| t.payee = w.judges[0].clone(), Error::SameParty),
        (&|t| t.certifier = w.judges[1].clone(), Error::SameParty),
        (&|t| t.payee = w.site.address.clone(), Error::BadLotTerms),
        (&|t| t.label = String::from_str(&w.e, ""), Error::BadLotTerms),
        (&|t| t.rate_bps = 0, Error::BadLotTerms),
        (&|t| t.rate_bps = 1_001, Error::BadLotTerms),
        (&|t| t.first_bps = 10_001, Error::BadLotTerms),
        (&|t| t.defects = 6 * 365 * DAY, Error::BadLotTerms),
        (&|t| t.long_stop = START, Error::BadLotTerms),
        (&|t| t.long_stop = START + 11 * 365 * DAY, Error::BadLotTerms),
    ];
    for (change, expected) in cases {
        let mut t = good.clone();
        change(&mut t);
        assert_eq!(err(w.site.try_offer_lot(&None, &t)), *expected);
    }
    assert_eq!(w.site.site().lots, 0);
}

#[test]
fn an_offer_is_accepted_or_withdrawn_once() {
    let w = World::new();
    let id = w.site.offer_lot(&None, &w.lot_terms(&w.main));
    assert_eq!(w.lot(id).status, LotStatus::Offered);
    // nothing works on a lot nobody has accepted
    assert_eq!(err(w.site.try_pay_invoice(&id, &1, &U, &doc(&w.e, 0))), Error::WrongStatus);
    assert_eq!(err(w.site.try_offer_lot(&Some(id), &w.lot_terms(&w.sub))), Error::WrongStatus);
    assert_eq!(err(w.site.try_certify(&id, &doc(&w.e, 0))), Error::WrongStatus);
    assert_eq!(err(w.site.try_claim(&id, &w.client, &U, &doc(&w.e, 0))), Error::WrongStatus);
    assert_eq!(err(w.site.try_set_payout(&id, &w.main)), Error::WrongStatus);
    assert_eq!(err(w.site.try_accept_lot(&id, &w.site.address)), Error::BadLotTerms);

    w.site.withdraw_offer(&id);
    assert_eq!(w.lot(id).status, LotStatus::Withdrawn);
    assert_eq!(err(w.site.try_withdraw_offer(&id)), Error::WrongStatus);
    assert_eq!(err(w.site.try_accept_lot(&id, &w.main)), Error::WrongStatus);

    let second = w.open(None, &w.main);
    assert_eq!(err(w.site.try_withdraw_offer(&second)), Error::WrongStatus);
    assert_eq!(err(w.site.try_accept_lot(&second, &w.main)), Error::WrongStatus);
    assert_eq!(err(w.site.try_approve_lot(&second, &NO_LIMIT)), Error::WrongStatus);
}

#[test]
fn an_offer_cannot_be_accepted_after_its_long_stop() {
    let w = World::new();
    let id = w.site.offer_lot(&None, &w.lot_terms(&w.main));
    w.wait(LONG_STOP - START);
    assert_eq!(err(w.site.try_accept_lot(&id, &w.main)), Error::TooLate);
}

#[test]
fn the_chain_is_four_deep_and_no_deeper() {
    let w = World::new();
    let people = [w.main.clone(), w.sub.clone(), w.subsub.clone(), Address::generate(&w.e)];
    let mut parent = None;
    for (depth, payee) in people.iter().enumerate() {
        let id = w.open(parent, payee);
        assert_eq!(w.lot(id).depth, depth as u32);
        parent = Some(id);
    }
    let fifth = Address::generate(&w.e);
    assert_eq!(err(w.site.try_offer_lot(&parent, &w.lot_terms(&fifth))), Error::TooDeep);
}

#[test]
fn approval_needs_an_approved_parent_and_the_same_certifier() {
    let w = World::new();
    let root = w.open(None, &w.main);
    let mut other = w.lot_terms(&w.sub);
    other.certifier = Address::generate(&w.e);
    let friend = w.site.offer_lot(&Some(root), &other);
    w.site.accept_lot(&friend, &w.sub);
    assert_eq!(err(w.site.try_approve_lot(&friend, &NO_LIMIT)), Error::CertifierNotShared);

    let middle = w.site.offer_lot(&Some(root), &w.lot_terms(&w.sub));
    w.site.accept_lot(&middle, &w.sub);
    let below = w.site.offer_lot(&Some(middle), &w.lot_terms(&w.subsub));
    assert_eq!(err(w.site.try_approve_lot(&below, &NO_LIMIT)), Error::WrongStatus);
    w.site.approve_lot(&middle, &NO_LIMIT);
    w.site.approve_lot(&below, &NO_LIMIT);
    assert_eq!(err(w.site.try_approve_lot(&below, &NO_LIMIT)), Error::WrongStatus);
}

#[test]
fn pages_of_lots() {
    let w = World::new();
    for _ in 0..23 {
        w.site.offer_lot(&None, &w.lot_terms(&w.main));
    }
    assert_eq!(w.site.lots(&0, &100).len(), 20);
    assert_eq!(w.site.lots(&21, &20).len(), 3);
    assert_eq!(w.site.lots(&24, &20).len(), 0);
}
