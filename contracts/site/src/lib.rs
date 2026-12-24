#![no_std]
//! Holdback: the neutral account of one building site.
//!
//! One contract per site. It has no administrator, no pause and no upgrade. Money leaves it only
//! towards a payee whose work was certified (or whose certificate counts as given), or back towards a
//! payer whose claim the payee accepted or an adjudicator upheld.
//!
//! Layout: `interface` is the whole public surface. `desk` reads and writes storage and the record,
//! `settle` applies what time has decided, `lots`, `money`, `completion`, `claims` and `changes` do the
//! rest. The arithmetic of the money is in the crate `holdback-books`.
#![deny(unsafe_code)]

mod applications;
mod chain;
mod changes;
mod claims;
mod completion;
mod desk;
pub mod interface;
mod lots;
mod money;
pub mod record;
mod settle;

pub use holdback_rules::{error, limits, types};

use soroban_sdk::{
    contract, contractimpl, panic_with_error, symbol_short, token, vec, Address, BytesN, Env, Vec,
};

use desk::Desk;
use error::Error;
use interface::HoldbackSite;
use types::{
    Application, ApplicationRequest, Case, Change, Health, Key, Lot, LotTerms, Paid, Proposal, Receipt,
    Share, SiteState, Terms,
};

#[contract]
pub struct Site;

#[contractimpl]
impl Site {
    pub fn __constructor(e: Env, terms: Terms) {
        if terms.vault.is_some() {
            panic_with_error!(&e, Error::VaultOff);
        }
        let me = e.current_contract_address();
        if !holdback_rules::terms_are_sound(&terms) || terms.adjudicators.contains(&me) {
            panic_with_error!(&e, Error::BadTerms);
        }
        let empty =
            SiteState { lots: 0, cases: 0, changes: 0, seq: 0, tip: record::genesis(&e, &terms), owed: 0 };
        let state = record::append(
            &e,
            empty,
            symbol_short!("opened"),
            0,
            terms.client.clone(),
            vec![&e],
            terms.deed.clone(),
        );
        record::Founded { terms: terms.clone() }.publish(&e);
        let store = e.storage().instance();
        store.set(&Key::Terms, &terms);
        store.set(&Key::Client, &terms.client);
        store.set(&Key::State, &state);
        store.extend_ttl(limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
    }
}

#[contractimpl]
impl HoldbackSite for Site {
    fn terms(e: Env) -> Terms {
        desk::read_terms(&e)
    }

    fn site(e: Env) -> SiteState {
        desk::read_state(&e)
    }

    fn client(e: Env) -> Address {
        desk::read_client(&e)
    }

    fn version(_e: Env) -> u32 {
        limits::VERSION
    }

    fn health(e: Env) -> Health {
        let terms = desk::read_terms(&e);
        Health {
            in_account: token::TokenClient::new(&e, &terms.token).balance(&e.current_contract_address()),
            in_vault: 0,
            owed: desk::read_state(&e).owed,
        }
    }

    fn lot(e: Env, lot: u32) -> Result<Lot, Error> {
        let mut desk = Desk::peek(&e);
        settle::lot(&mut desk, lot)
    }

    fn lots(e: Env, from: u32, limit: u32) -> Vec<Lot> {
        let mut desk = Desk::peek(&e);
        let mut found = vec![&e];
        let first = from.max(1);
        let end = first.saturating_add(limit.min(limits::MAX_PAGE));
        for id in first..end {
            match settle::lot(&mut desk, id) {
                Ok(lot) => found.push_back(lot),
                Err(_) => break,
            }
        }
        found
    }

    fn case(e: Env, case: u32) -> Result<Case, Error> {
        let mut desk = Desk::peek(&e);
        let lot = desk.case(case)?.lot;
        settle::lot(&mut desk, lot)?;
        desk.case(case)
    }

    fn proposal(e: Env, change: u32) -> Result<Proposal, Error> {
        desk::read_proposal(&e, change)
    }

    fn last_day(e: Env, lot: u32) -> Result<u64, Error> {
        let mut desk = Desk::peek(&e);
        let lot = settle::lot(&mut desk, lot)?;
        let p = &desk.terms.periods;
        let start = if lot.completed_at > 0 { lot.completed_at } else { lot.terms.long_stop };
        let claims_end = start.saturating_add(lot.terms.defects);
        let deciding = p.decide.saturating_mul(u64::from(desk.terms.adjudicators.len()));
        Ok(claims_end.saturating_add(p.answer).saturating_add(deciding))
    }

    fn offer_lot(e: Env, parent: Option<u32>, terms: LotTerms) -> Result<u32, Error> {
        lots::offer(&e, parent, terms)
    }

    fn withdraw_offer(e: Env, lot: u32) -> Result<(), Error> {
        lots::withdraw(&e, lot)
    }

    fn accept_lot(e: Env, lot: u32, payout: Address) -> Result<(), Error> {
        lots::accept(&e, lot, payout)
    }

    fn approve_lot(e: Env, lot: u32, limit: i128) -> Result<(), Error> {
        lots::approve(&e, lot, limit)
    }

    fn pay_invoice(e: Env, lot: u32, number: u32, gross: i128, doc: BytesN<32>) -> Result<Receipt, Error> {
        money::pay_invoice(&e, lot, number, gross, doc)
    }

    fn application(e: Env, lot: u32) -> Result<Application, Error> {
        applications::read(&e, lot).ok_or(Error::NoApplication)
    }

    fn asking(e: Env, lot: u32) -> Vec<u32> {
        applications::asking(&e, lot)
    }

    fn quote(e: Env, lot: u32) -> Result<Vec<Share>, Error> {
        chain::quote(&e, lot)
    }

    fn apply_payment(e: Env, lot: u32, request: ApplicationRequest) -> Result<BytesN<32>, Error> {
        applications::apply(&e, lot, request)
    }

    fn withdraw_application(e: Env, lot: u32) -> Result<(), Error> {
        applications::withdraw(&e, lot)
    }

    fn return_application(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error> {
        applications::give_back(&e, lot, doc)
    }

    fn pay_application(e: Env, lot: u32, digest: BytesN<32>) -> Result<Paid, Error> {
        chain::pay(&e, lot, digest)
    }

    fn pay_early(e: Env, lot: u32, digest: BytesN<32>, amount: i128) -> Result<i128, Error> {
        chain::pay_early(&e, lot, digest, amount)
    }

    fn apply_completion(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error> {
        completion::apply(&e, lot, doc)
    }

    fn certify(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error> {
        completion::certify(&e, lot, doc)
    }

    fn reject(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error> {
        completion::reject(&e, lot, doc)
    }

    fn contest_rejection(e: Env, lot: u32, doc: BytesN<32>) -> Result<u32, Error> {
        completion::contest(&e, lot, doc)
    }

    fn decide_completion(e: Env, case: u32, complete: bool, doc: BytesN<32>) -> Result<(), Error> {
        completion::decide(&e, case, complete, doc)
    }

    fn claim(e: Env, lot: u32, by: Address, amount: i128, doc: BytesN<32>) -> Result<u32, Error> {
        claims::open(&e, lot, by, amount, doc)
    }

    fn answer(e: Env, case: u32, accept: i128, doc: BytesN<32>) -> Result<(), Error> {
        claims::answer(&e, case, accept, doc)
    }

    fn withdraw_claim(e: Env, case: u32) -> Result<(), Error> {
        claims::withdraw(&e, case)
    }

    fn decide_claim(e: Env, case: u32, award: i128, doc: BytesN<32>) -> Result<(), Error> {
        claims::decide(&e, case, award, doc)
    }

    fn release(e: Env, lot: u32) -> Result<i128, Error> {
        money::release(&e, lot)
    }

    fn refund(e: Env, lot: u32, amount: i128, doc: BytesN<32>) -> Result<(), Error> {
        money::refund(&e, lot, amount, doc)
    }

    fn set_payout(e: Env, lot: u32, to: Address) -> Result<(), Error> {
        money::set_payout(&e, lot, to)
    }

    fn return_stray(e: Env, by: Address, to: Address, amount: i128) -> Result<(), Error> {
        money::return_stray(&e, by, to, amount)
    }

    fn propose(e: Env, by: Address, change: Change, doc: BytesN<32>) -> Result<u32, Error> {
        changes::propose(&e, by, change, doc)
    }

    fn agree(e: Env, by: Address, change: u32) -> Result<(), Error> {
        changes::agree(&e, by, change)
    }

    fn object(e: Env, by: Address, change: u32) -> Result<(), Error> {
        changes::object(&e, by, change)
    }

    fn execute(e: Env, change: u32) -> Result<(), Error> {
        changes::execute(&e, change)
    }

    fn touch(e: Env, lot: u32) -> Result<(), Error> {
        desk::touch(&e, lot)
    }
}
