//! One call's view of the storage: what was read, what changed, and the record that goes with it.
//!
//! Nothing is written until `save`. A desk opened with `peek` is for reading: it applies the rules of
//! time in memory and writes neither storage nor events.

use soroban_sdk::{token, Address, BytesN, Env, Map, Symbol, Vec};

use crate::{
    error::Error,
    limits, record,
    types::{Case, Key, Lot, Proposal, SiteState, Terms},
};

pub fn read_terms(e: &Env) -> Terms {
    // Written by the constructor, lives as long as the code of the site.
    e.storage().instance().get(&Key::Terms).unwrap()
}

pub fn read_state(e: &Env) -> SiteState {
    e.storage().instance().get(&Key::State).unwrap()
}

pub fn read_client(e: &Env) -> Address {
    e.storage().instance().get(&Key::Client).unwrap()
}

pub fn read_proposal(e: &Env, id: u32) -> Result<Proposal, Error> {
    e.storage().persistent().get(&Key::Change(id)).ok_or(Error::NoSuchChange)
}

pub fn keep(e: &Env, key: &Key) {
    e.storage().persistent().extend_ttl(key, limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
}

fn keep_instance(e: &Env) {
    e.storage().instance().extend_ttl(limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
}

pub fn is_company(e: &Env, who: &Address) -> bool {
    e.storage().persistent().has(&Key::Company(who.clone()))
}

pub fn mark_company(e: &Env, who: &Address) {
    let key = Key::Company(who.clone());
    e.storage().persistent().set(&key, &true);
    keep(e, &key);
}

pub fn proposed_client(e: &Env) -> Option<Address> {
    e.storage().instance().get(&Key::ProposedClient)
}

/// Keeps a lot, its open cases, the site and its code alive. Changes nothing.
pub fn touch(e: &Env, lot: u32) -> Result<(), Error> {
    let stored: Lot = e.storage().persistent().get(&Key::Lot(lot)).ok_or(Error::NoSuchLot)?;
    keep(e, &Key::Lot(lot));
    if is_company(e, &stored.terms.payee) {
        keep(e, &Key::Company(stored.terms.payee.clone()));
    }
    for case in stored.open_cases.iter() {
        keep(e, &Key::Case(case));
    }
    for key in [Key::App(lot), Key::Asking(lot)] {
        if e.storage().persistent().has(&key) {
            keep(e, &key);
        }
    }
    keep_instance(e);
    Ok(())
}

pub struct Desk {
    pub e: Env,
    pub me: Address,
    /// The terms as opened. For the client of today use `client`.
    pub terms: Terms,
    pub client: Address,
    pub state: SiteState,
    pub now: u64,
    lots: Map<u32, Lot>,
    cases: Map<u32, Case>,
    changed_lots: Vec<u32>,
    changed_cases: Vec<u32>,
    quiet: bool,
}

impl Desk {
    pub fn open(e: &Env) -> Self {
        Desk {
            me: e.current_contract_address(),
            terms: read_terms(e),
            client: read_client(e),
            state: read_state(e),
            now: e.ledger().timestamp(),
            lots: Map::new(e),
            cases: Map::new(e),
            changed_lots: Vec::new(e),
            changed_cases: Vec::new(e),
            quiet: false,
            e: e.clone(),
        }
    }

    /// For reading only.
    pub fn peek(e: &Env) -> Self {
        Desk { quiet: true, ..Desk::open(e) }
    }

    pub fn token(&self) -> token::TokenClient<'static> {
        token::TokenClient::new(&self.e, &self.terms.token)
    }

    fn stored_lot(&self, id: u32) -> Result<Lot, Error> {
        match self.lots.get(id) {
            Some(lot) => Ok(lot),
            None => self.e.storage().persistent().get(&Key::Lot(id)).ok_or(Error::NoSuchLot),
        }
    }

    /// The lot with its payer of today: the client, or the payee of the lot above.
    pub fn lot(&mut self, id: u32) -> Result<Lot, Error> {
        let mut lot = self.stored_lot(id)?;
        lot.payer = match lot.parent {
            None => self.client.clone(),
            Some(parent) => self.stored_lot(parent)?.terms.payee,
        };
        self.lots.set(id, lot.clone());
        Ok(lot)
    }

    pub fn put_lot(&mut self, lot: &Lot) {
        self.lots.set(lot.id, lot.clone());
        if !self.changed_lots.contains(lot.id) {
            self.changed_lots.push_back(lot.id);
        }
    }

    pub fn case(&mut self, id: u32) -> Result<Case, Error> {
        if let Some(case) = self.cases.get(id) {
            return Ok(case);
        }
        let case: Case = self.e.storage().persistent().get(&Key::Case(id)).ok_or(Error::NoSuchCase)?;
        self.cases.set(id, case.clone());
        Ok(case)
    }

    pub fn put_case(&mut self, case: &Case) {
        self.cases.set(case.id, case.clone());
        if !self.changed_cases.contains(case.id) {
            self.changed_cases.push_back(case.id);
        }
    }

    pub fn put_proposal(&self, proposal: &Proposal) {
        let key = Key::Change(proposal.id);
        self.e.storage().persistent().set(&key, proposal);
        keep(&self.e, &key);
    }

    /// Writes one entry of the record.
    pub fn note(&mut self, kind: &str, lot: u32, by: &Address, amounts: &[i128], doc: &BytesN<32>) {
        if self.quiet {
            return;
        }
        let mut list = Vec::new(&self.e);
        for amount in amounts {
            list.push_back(*amount);
        }
        self.note_list(kind, lot, by, list, doc);
    }

    /// The same, for an entry whose length depends on the site.
    pub fn note_list(&mut self, kind: &str, lot: u32, by: &Address, list: Vec<i128>, doc: &BytesN<32>) {
        if self.quiet {
            return;
        }
        let kind = Symbol::new(&self.e, kind);
        self.state = record::append(&self.e, self.state.clone(), kind, lot, by.clone(), list, doc.clone());
    }

    /// An entry without a document.
    pub fn note_plain(&mut self, kind: &str, lot: u32, by: &Address, amounts: &[i128]) {
        let none = BytesN::from_array(&self.e, &[0; 32]);
        self.note(kind, lot, by, amounts, &none);
    }

    /// Writes everything that changed.
    pub fn save(&mut self) {
        if self.quiet {
            return;
        }
        let store = self.e.storage().persistent();
        for id in self.changed_lots.iter() {
            if let Some(lot) = self.lots.get(id) {
                store.set(&Key::Lot(id), &lot);
                keep(&self.e, &Key::Lot(id));
            }
        }
        for id in self.changed_cases.iter() {
            if let Some(case) = self.cases.get(id) {
                store.set(&Key::Case(id), &case);
                keep(&self.e, &Key::Case(id));
            }
        }
        let instance = self.e.storage().instance();
        instance.set(&Key::State, &self.state);
        instance.set(&Key::Client, &self.client);
        keep_instance(&self.e);
        self.changed_lots = Vec::new(&self.e);
        self.changed_cases = Vec::new(&self.e);
    }
}
