#![no_std]
//! Opens sites. Whoever finds an address in `is_site` knows that it runs the one code this factory
//! was made with and holds one of its tokens. No administrator: a new version is a new factory.
#![deny(unsafe_code)]

use holdback_rules::{error::Error, limits, terms_are_sound, types::Terms};
use soroban_sdk::{
    contract, contractevent, contractimpl, contracttype, xdr::ToXdr, Address, Bytes, BytesN,
    ContractExecutable, Env, Vec,
};

#[contracttype]
#[derive(Clone)]
enum Key {
    SiteWasm,
    Tokens,
    Count,
    Site(Address),
}

#[contractevent(topics = ["opened"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Opened {
    #[topic]
    pub site: Address,
    pub client: Address,
    pub number: u32,
}

#[contract]
pub struct Factory;

#[contractimpl]
impl Factory {
    pub fn __constructor(e: Env, site_wasm: BytesN<32>, tokens: Vec<Address>) {
        let store = e.storage().instance();
        store.set(&Key::SiteWasm, &site_wasm);
        store.set(&Key::Tokens, &tokens);
        store.set(&Key::Count, &0u32);
        store.extend_ttl(limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
    }

    /// Signed by the client of the terms. The same client and salt give the same address.
    pub fn open(e: Env, salt: BytesN<32>, terms: Terms) -> Result<Address, Error> {
        terms.client.require_auth();
        if terms.vault.is_some() {
            return Err(Error::VaultOff);
        }
        if !terms_are_sound(&terms) || !Self::tokens(e.clone()).contains(&terms.token) {
            return Err(Error::BadTerms);
        }
        // The client is part of the salt, so nobody else can take the address first.
        let mut seed: Bytes = terms.client.clone().to_xdr(&e);
        seed.append(&salt.into());
        let salt: BytesN<32> = e.crypto().sha256(&seed).into();
        let client = terms.client.clone();
        let site = e
            .deployer()
            .with_current_contract(salt)
            .deploy_contract(ContractExecutable::Wasm(Self::site_wasm(e.clone())), (terms,));

        let store = e.storage().instance();
        let number: u32 = store.get(&Key::Count).unwrap_or(0) + 1;
        store.set(&Key::Count, &number);
        store.extend_ttl(limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
        let key = Key::Site(site.clone());
        e.storage().persistent().set(&key, &number);
        e.storage().persistent().extend_ttl(&key, limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
        Opened { site: site.clone(), client, number }.publish(&e);
        Ok(site)
    }

    pub fn is_site(e: Env, address: Address) -> bool {
        let key = Key::Site(address);
        let known = e.storage().persistent().has(&key);
        if known {
            e.storage().persistent().extend_ttl(&key, limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
        }
        known
    }

    /// The version of the code this factory deploys. It never changes: a new version is a new factory.
    pub fn version(_e: Env) -> u32 {
        limits::VERSION
    }

    pub fn site_wasm(e: Env) -> BytesN<32> {
        // Written by the constructor, lives as long as the factory.
        e.storage().instance().get(&Key::SiteWasm).unwrap()
    }

    pub fn tokens(e: Env) -> Vec<Address> {
        e.storage().instance().get(&Key::Tokens).unwrap()
    }
}
