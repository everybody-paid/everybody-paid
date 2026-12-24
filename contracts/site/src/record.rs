//! The record of a site as a hash chain.
//!
//! RPC nodes keep events for about seven days, a holdback lasts for years. So the contract keeps one hash that
//! covers every entry since the opening. Whoever holds the entries, from the service or from a printed
//! statement, can recompute it and compare it with the chain.
//!
//! Idea carried over from our audit anchor (project Ration, November 2026, NEAR): strict sequence, one tip.
//! New here: the contract computes the chain itself instead of storing a hash that a server sends.

use soroban_sdk::{contractevent, xdr::ToXdr, Address, Bytes, BytesN, Env, Symbol, Vec};

use crate::types::{Application, Change, Entry, LotTerms, SiteState, Terms};

#[contractevent(topics = ["entry"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recorded {
    #[topic]
    pub kind: Symbol,
    #[topic]
    pub lot: u32,
    pub seq: u32,
    pub at: u64,
    pub by: Address,
    pub amounts: Vec<i128>,
    pub doc: BytesN<32>,
    pub tip: BytesN<32>,
}

// An entry says what happened and moved. The events below carry what an entry has no room for, so that
// the events of a site alone give every state back. They are not part of the hash chain: what they say
// about money, payout and changes is covered by the entries (amounts, or the SHA-256 in `doc`); the
// parties of an offer are covered when they sign (`by` of a later entry).

#[contractevent(topics = ["founded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Founded {
    pub terms: Terms,
}

#[contractevent(topics = ["offer"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    #[topic]
    pub lot: u32,
    pub parent: Option<u32>,
    pub terms: LotTerms,
}

/// Where a payee wants his money: at acceptance and at every change.
#[contractevent(topics = ["payout"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payout {
    #[topic]
    pub lot: u32,
    pub to: Address,
}

#[contractevent(topics = ["change"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asked {
    #[topic]
    pub id: u32,
    pub change: Change,
}

/// An application for payment in full. The entry `applied` carries its digest.
#[contractevent(topics = ["application"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Submitted {
    #[topic]
    pub lot: u32,
    pub application: Application,
}

/// `sha256(xdr(site address) || xdr(terms))`: a chain belongs to one site and one set of terms.
pub fn genesis(e: &Env, terms: &Terms) -> BytesN<32> {
    let mut bytes: Bytes = e.current_contract_address().to_xdr(e);
    bytes.append(&terms.clone().to_xdr(e));
    e.crypto().sha256(&bytes).into()
}

/// `sha256(previous tip || xdr(entry))`
pub fn next_tip(e: &Env, previous: &BytesN<32>, entry: &Entry) -> BytesN<32> {
    let mut bytes: Bytes = previous.clone().into();
    bytes.append(&entry.clone().to_xdr(e));
    e.crypto().sha256(&bytes).into()
}

/// Adds one entry, publishes it and returns the state with the new number and tip.
pub fn append(
    e: &Env,
    state: SiteState,
    kind: Symbol,
    lot: u32,
    by: Address,
    amounts: Vec<i128>,
    doc: BytesN<32>,
) -> SiteState {
    let entry = Entry { seq: state.seq + 1, at: e.ledger().timestamp(), kind, lot, by, amounts, doc };
    let tip = next_tip(e, &state.tip, &entry);
    let Entry { seq, at, kind, lot, by, amounts, doc } = entry;
    Recorded { kind, lot, seq, at, by, amounts, doc, tip: tip.clone() }.publish(e);
    SiteState { seq, tip, ..state }
}
