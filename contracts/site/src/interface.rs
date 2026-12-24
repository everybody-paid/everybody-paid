//! The whole interface of a site, checked by the compiler. `SiteClient` is generated from it.
//! What each function does, step by step: docs/CONTRACT.md.

use soroban_sdk::{contractclient, Address, BytesN, Env, Vec};

use crate::{
    error::Error,
    types::{
        Application, ApplicationRequest, Case, Change, Health, Lot, LotTerms, Paid, Proposal, Receipt, Share,
        SiteState, Terms,
    },
};

#[contractclient(name = "SiteClient")]
pub trait HoldbackSite {
    // Reading
    fn terms(e: Env) -> Terms;
    fn site(e: Env) -> SiteState;
    fn health(e: Env) -> Health;
    fn lot(e: Env, lot: u32) -> Result<Lot, Error>;
    fn lots(e: Env, from: u32, limit: u32) -> Vec<Lot>;
    fn case(e: Env, case: u32) -> Result<Case, Error>;
    fn last_day(e: Env, lot: u32) -> Result<u64, Error>;
    fn proposal(e: Env, change: u32) -> Result<Proposal, Error>;
    /// The client of today. `terms().client` is the one who opened the site.
    fn client(e: Env) -> Address;
    fn version(e: Env) -> u32;

    // Contracts on the site
    fn offer_lot(e: Env, parent: Option<u32>, terms: LotTerms) -> Result<u32, Error>;
    fn withdraw_offer(e: Env, lot: u32) -> Result<(), Error>;
    fn accept_lot(e: Env, lot: u32, payout: Address) -> Result<(), Error>;
    fn approve_lot(e: Env, lot: u32, limit: i128) -> Result<(), Error>;

    // Money in
    fn pay_invoice(e: Env, lot: u32, number: u32, gross: i128, doc: BytesN<32>) -> Result<Receipt, Error>;

    // The whole chain: applications for payment and the one press that pays them
    fn application(e: Env, lot: u32) -> Result<Application, Error>;
    /// Lots directly below that applied. Some may no longer be waiting: read their application.
    fn asking(e: Env, lot: u32) -> Vec<u32>;
    /// What `pay_application` would do now, the paid lot first. Fails as the payment would.
    fn quote(e: Env, lot: u32) -> Result<Vec<Share>, Error>;
    fn apply_payment(e: Env, lot: u32, request: ApplicationRequest) -> Result<BytesN<32>, Error>;
    fn withdraw_application(e: Env, lot: u32) -> Result<(), Error>;
    fn return_application(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error>;
    fn pay_application(e: Env, lot: u32, digest: BytesN<32>) -> Result<Paid, Error>;
    fn pay_early(e: Env, lot: u32, digest: BytesN<32>, amount: i128) -> Result<i128, Error>;

    // Completion
    fn apply_completion(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error>;
    fn certify(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error>;
    fn reject(e: Env, lot: u32, doc: BytesN<32>) -> Result<(), Error>;
    fn contest_rejection(e: Env, lot: u32, doc: BytesN<32>) -> Result<u32, Error>;
    fn decide_completion(e: Env, case: u32, complete: bool, doc: BytesN<32>) -> Result<(), Error>;

    // Claims
    fn claim(e: Env, lot: u32, by: Address, amount: i128, doc: BytesN<32>) -> Result<u32, Error>;
    fn answer(e: Env, case: u32, accept: i128, doc: BytesN<32>) -> Result<(), Error>;
    fn withdraw_claim(e: Env, case: u32) -> Result<(), Error>;
    fn decide_claim(e: Env, case: u32, award: i128, doc: BytesN<32>) -> Result<(), Error>;

    // Money out
    fn release(e: Env, lot: u32) -> Result<i128, Error>;
    fn refund(e: Env, lot: u32, amount: i128, doc: BytesN<32>) -> Result<(), Error>;
    fn set_payout(e: Env, lot: u32, to: Address) -> Result<(), Error>;
    /// Sends back what was transferred straight to the address and so belongs to no lot:
    /// `health().in_account - health().owed`.
    fn return_stray(e: Env, by: Address, to: Address, amount: i128) -> Result<(), Error>;

    // Changes that need more than one party
    fn propose(e: Env, by: Address, change: Change, doc: BytesN<32>) -> Result<u32, Error>;
    fn agree(e: Env, by: Address, change: u32) -> Result<(), Error>;
    fn object(e: Env, by: Address, change: u32) -> Result<(), Error>;
    fn execute(e: Env, change: u32) -> Result<(), Error>;

    // Upkeep
    fn touch(e: Env, lot: u32) -> Result<(), Error>;
}
