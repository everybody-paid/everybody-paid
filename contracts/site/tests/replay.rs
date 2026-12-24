//! Rebuilds a site from its events alone, and compares the result with what the contract stores.
//! This is the reader a service needs: entries for what happened, the other events for what an entry has
//! no room for. The hash chain is recomputed on the way.

use std::collections::BTreeMap;

use holdback_site::{
    record,
    types::{Case, Change, Entry, Key, Lot, LotTerms, Proposal, Terms},
};
use soroban_sdk::{
    contracttype, testutils::Events as _, xdr, xdr::ToXdr, Address, BytesN, Env, Symbol, TryFromVal, Val, Vec,
};

use crate::world::{World, START};

#[contracttype]
#[derive(Clone)]
struct Data {
    pub seq: u32,
    at: u64,
    by: Address,
    amounts: Vec<i128>,
    doc: BytesN<32>,
    tip: BytesN<32>,
}

#[contracttype]
#[derive(Clone)]
struct Founded {
    terms: Terms,
}

#[contracttype]
#[derive(Clone)]
pub struct Offer {
    pub parent: Option<u32>,
    pub terms: LotTerms,
}

#[contracttype]
#[derive(Clone)]
struct Payout {
    to: Address,
}

#[contracttype]
#[derive(Clone)]
struct Asked {
    change: Change,
}

fn read<T: TryFromVal<Env, Val>>(e: &Env, value: &xdr::ScVal) -> T {
    let val = Val::try_from_val(e, value).expect("value");
    T::try_from_val(e, &val).ok().expect("type")
}

/// What one call published about the site.
pub struct Published {
    topics: std::vec::Vec<xdr::ScVal>,
    data: xdr::ScVal,
}

/// The events of the last call, of this site only. Call it right after the call.
pub fn published(w: &World) -> std::vec::Vec<Published> {
    let all = w.e.events().all().filter_by_contract(&w.site.address);
    all.events()
        .iter()
        .map(|event| {
            let xdr::ContractEventBody::V0(body) = &event.body;
            Published { topics: body.topics.to_vec(), data: body.data.clone() }
        })
        .collect()
}

#[derive(Default)]
pub struct Replay {
    pub terms: Option<Terms>,
    pub client: Option<Address>,
    pub lots: BTreeMap<u32, Lot>,
    pub cases: BTreeMap<u32, Case>,
    pub proposals: BTreeMap<u32, Proposal>,
    pub owed: i128,
    seq: u32,
    pub tip: Option<BytesN<32>>,
    // carried by the event before the entry that uses it
    pub offer: Option<Offer>,
    pub payout: Option<Address>,
    pub asked: Option<Change>,
}

impl Replay {
    /// For a reader who comes after the opening: the terms give the start of the chain and the first
    /// entry, which this writes out again.
    pub fn founded(w: &World) -> Replay {
        let e = &w.e;
        let terms = w.site.terms();
        let mut bytes = w.site.address.clone().to_xdr(e);
        bytes.append(&terms.clone().to_xdr(e));
        let genesis: BytesN<32> = e.crypto().sha256(&bytes).into();
        let entry = Entry {
            seq: 1,
            at: START,
            kind: Symbol::new(e, "opened"),
            lot: 0,
            by: terms.client.clone(),
            amounts: Vec::new(e),
            doc: terms.deed.clone(),
        };
        let tip = e.as_contract(&w.site.address, || record::next_tip(e, &genesis, &entry));
        assert_eq!(tip, w.site.site().tip, "the first entry");
        Replay {
            client: Some(terms.client.clone()),
            terms: Some(terms),
            seq: 1,
            tip: Some(tip),
            ..Replay::default()
        }
    }

    pub fn apply(&mut self, e: &Env, site: &Address, events: &[Published]) {
        for event in events {
            let name: Symbol = read(e, &event.topics[0]);
            if name == Symbol::new(e, "founded") {
                let terms = read::<Founded>(e, &event.data).terms;
                let mut bytes = site.clone().to_xdr(e);
                bytes.append(&terms.clone().to_xdr(e));
                self.tip = Some(e.crypto().sha256(&bytes).into());
                self.client = Some(terms.client.clone());
                self.terms = Some(terms);
            } else if name == Symbol::new(e, "offer") {
                self.offer = Some(read(e, &event.data));
            } else if name == Symbol::new(e, "payout") {
                self.payout = Some(read::<Payout>(e, &event.data).to);
            } else if name == Symbol::new(e, "change") {
                self.asked = Some(read::<Asked>(e, &event.data).change);
            } else if name == Symbol::new(e, "entry") {
                let kind: Symbol = read(e, &event.topics[1]);
                let lot: u32 = read(e, &event.topics[2]);
                let d: Data = read(e, &event.data);
                let entry =
                    Entry { seq: d.seq, at: d.at, kind, lot, by: d.by, amounts: d.amounts, doc: d.doc };
                assert_eq!(entry.seq, self.seq + 1, "an entry is missing");
                let previous = self.tip.clone().expect("the site was never founded");
                let tip = e.as_contract(site, || record::next_tip(e, &previous, &entry));
                assert_eq!(tip, d.tip, "the chain does not hold at entry {}", entry.seq);
                (self.seq, self.tip) = (entry.seq, Some(tip));
                self.entry(e, site, &entry);
            }
        }
    }

    /// Everything the contract stores, against everything the events say.
    pub fn assert_same(&self, w: &World) {
        let state = w.site.site();
        assert_eq!((state.seq, Some(state.tip)), (self.seq, self.tip.clone()), "record");
        assert_eq!(state.owed, self.owed, "owed");
        assert_eq!(state.lots as usize, self.lots.len(), "lots");
        assert_eq!(state.cases as usize, self.cases.len(), "cases");
        assert_eq!(state.changes as usize, self.proposals.len(), "changes");
        assert_eq!(Some(w.site.client()), self.client, "client");
        assert_eq!(Some(w.site.terms()), self.terms, "terms");
        for (id, mine) in &self.lots {
            let mut stored: Lot = w.stored(&Key::Lot(*id));
            // the stored payer is only a copy: every call computes it
            stored.payer = self.payer(*id);
            let mine = Lot { payer: self.payer(*id), ..mine.clone() };
            assert_eq!(stored, mine, "lot {id}");
        }
        for (id, mine) in &self.cases {
            assert_eq!(w.stored::<Case>(&Key::Case(*id)), *mine, "case {id}");
        }
        for (id, mine) in &self.proposals {
            assert_eq!(w.stored::<Proposal>(&Key::Change(*id)), *mine, "proposal {id}");
        }
    }
}
