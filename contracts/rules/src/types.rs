//! Everything that crosses the border of the contract. docs/INTERFACES.md explains the use.
//! Amounts are in the smallest unit of the token (7 decimals for USDC). Times are unix seconds.

pub use crate::application::{Application, ApplicationRequest, Paid, Share};
use soroban_sdk::{contracttype, Address, BytesN, String, Symbol, Vec};

/// How long somebody may stay silent before the rules move on without him. Seconds.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Periods {
    /// The certifier, after the payee has reported completion. Then the certificate counts as given.
    pub certify: u64,
    /// The payee, after a claim. Then the claim goes to the adjudicator, it is never taken as accepted.
    pub answer: u64,
    /// Each adjudicator in turn. After the last one the claim falls away.
    pub decide: u64,
    /// A party that is to be replaced because its key is lost, to object.
    pub object: u64,
}

/// Fixed when the site is opened. No function changes them.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Terms {
    pub title: String,
    pub client: Address,
    pub token: Address,
    /// SHA-256 of the signed agreement.
    pub deed: BytesN<32>,
    /// One to three, in the order in which they take over from each other.
    pub adjudicators: Vec<Address>,
    pub periods: Periods,
    /// The part of a lot's holdback that its payee cannot pass down to his subcontractors.
    pub min_own_bps: u32,
    /// Optional vault (SEP-56). `None`: the money only lies there.
    pub vault: Option<Address>,
}

/// One contract on the site: a payer, a payee and what is kept back.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LotTerms {
    pub label: String,
    pub payee: Address,
    pub certifier: Address,
    pub rate_bps: u32,
    /// The part released at completion, the rest after the defects period.
    pub first_bps: u32,
    /// Length of the defects period in seconds.
    pub defects: u64,
    /// If nobody has reported or certified completion by then, the defects period starts by itself.
    pub long_stop: u64,
    /// SHA-256 of the signed contract.
    pub deed: BytesN<32>,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum LotStatus {
    Offered = 0,
    Open = 1,
    Applied = 2,
    Defects = 3,
    Closed = 4,
    Withdrawn = 5,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lot {
    /// From 1. In the record 0 stands for the site as a whole.
    pub id: u32,
    pub parent: Option<u32>,
    pub depth: u32,
    pub payer: Address,
    pub terms: LotTerms,
    /// Where the payee wants his money. Starts as the address given at acceptance.
    pub payout: Address,
    pub status: LotStatus,
    /// The client has agreed that this lot may be fed from the lot above.
    pub approved: bool,
    pub invoices: u32,
    pub applied_at: u64,
    pub completed_at: u64,
    pub defects_end: u64,
    /// Belongs to the payee once the rules release it. Claims can reach it.
    pub held: i128,
    /// Set aside for open claims.
    pub reserved: i128,
    /// Released and waiting to be sent. Nobody can claim it any more.
    pub due: i128,
    /// Totals since the start: `paid_in + from_above + gains ==
    /// held + reserved + due + passed_down + released + awarded + refunded`.
    pub paid_in: i128,
    pub from_above: i128,
    pub gains: i128,
    pub passed_down: i128,
    pub released: i128,
    pub awarded: i128,
    pub refunded: i128,
    /// The part of `from_above` that went back into the lot above.
    pub returned_above: i128,
    /// Shares of the optional vault that stand behind `held`.
    pub shares: i128,
    /// The most of the money above that may ever stand behind this lot. Set by the client's approval.
    pub limit: i128,
    /// Awarded to the client out of what came from above. He reaches no more than that.
    pub to_client: i128,
    pub open_cases: Vec<u32>,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum CaseKind {
    Claim = 0,
    Completion = 1,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum CaseStatus {
    /// The payee may still answer.
    Waiting = 0,
    /// With the adjudicators.
    Contested = 1,
    Settled = 2,
    Withdrawn = 3,
    /// Every adjudicator stayed silent.
    Lapsed = 4,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub id: u32,
    pub lot: u32,
    pub kind: CaseKind,
    pub status: CaseStatus,
    pub by: Address,
    /// Still open. Falls when the payee accepts a part.
    pub amount: i128,
    pub awarded: i128,
    pub opened_at: u64,
    /// When the first adjudicator became responsible.
    pub contested_at: u64,
    pub doc: BytesN<32>,
    /// Claimed by the client, not by a payer further down. Decides where an award goes.
    pub by_client: bool,
    /// Opened before the lot was completed. Decides how freed money is split.
    pub before_completion: bool,
}

/// Changes that need more than one party.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Change {
    /// Payer and payee of the lot agree, and the client if the lot is fed from above.
    LongStop(u32, u64),
    /// The same parties agree.
    Certifier(u32, Address),
    /// Lost key: an adjudicator proposes, the payer (or the client) signs too, and the old address
    /// may object for `periods.object`.
    Payee(u32, Address),
    /// Lost key of the client: an adjudicator proposes, a company of the site signs too, and the old
    /// client and every company may object.
    Client(Address),
    /// Payer and payee of the lot agree to put its money into the vault, or to take it out.
    Vault(u32, bool),
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ProposalStatus {
    Open = 0,
    Done = 1,
    Objected = 2,
    /// A newer proposal about the same thing took its place.
    Replaced = 3,
}

/// A change somebody has asked for.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub id: u32,
    pub change: Change,
    pub by: Address,
    pub proposed_at: u64,
    pub agreed: Vec<Address>,
    pub status: ProposalStatus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SiteState {
    pub lots: u32,
    pub cases: u32,
    pub changes: u32,
    /// Number of the last entry in the record, and the hash that covers all entries up to it.
    pub seq: u32,
    pub tip: BytesN<32>,
    /// Sum of `held + reserved + due` over all lots.
    pub owed: i128,
}

/// What `pay_invoice` did with the gross amount.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub net: i128,
    pub holdback: i128,
    /// Covered by the holdback that already lies there for the payer.
    pub from_above: i128,
    /// Paid into the account from the payer's wallet.
    pub from_payer: i128,
    pub seq: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Health {
    pub in_account: i128,
    pub in_vault: i128,
    pub owed: i128,
}

/// One line of the record. Its XDR is what the hash chain covers.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub seq: u32,
    pub at: u64,
    pub kind: Symbol,
    pub lot: u32,
    /// Who did it. The address of the site itself where a period ran out.
    pub by: Address,
    pub amounts: Vec<i128>,
    pub doc: BytesN<32>,
}

#[contracttype]
#[derive(Clone)]
pub enum Key {
    Terms,
    State,
    Lot(u32),
    Case(u32),
    Change(u32),
    /// The client of today. The terms keep the one who opened the site.
    Client,
    /// Set for every address that ever accepted a lot: the companies whose money this is.
    Company(Address),
    /// The newest proposal of one kind about one lot.
    Newest(u32, u32),
    /// The adjudicator who proposed the client of today. He decides none of that client's claims.
    ProposedClient,
    /// The application for payment of a lot.
    App(u32),
    /// The lots directly below this one that have an application waiting.
    Asking(u32),
}
