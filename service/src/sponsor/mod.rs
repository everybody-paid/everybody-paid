//! Pays the network fee for calls signed by others. The signature covers function, amounts and
//! addresses, so the sponsor cannot change a call; it can only pay or refuse.

pub mod account;
pub mod calls;
pub mod policy;

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use stellar_xdr::{
    HostFunction, Preconditions, SorobanAuthorizationEntry, SorobanCredentials, TimeBounds, TimePoint,
};

use crate::{
    accounts,
    chain::Chain,
    keyring,
    store::Store,
    tx::{self, Key, Sent},
};
use policy::{Needs, Rules};

/// 0.8 XLM. Offering a contract is the dearest call: its new entry pays rent ahead, and the highest fee
/// with headroom came to 0.54 XLM on testnet.
pub const MAX_FEE: i64 = 8_000_000;
/// Paying a whole chain writes up to 32 lots at once. Its real fee is **not measured yet**; this is a
/// ceiling of 4 XLM until it is (docs/INTERFACES.md, section 3).
pub const MAX_CHAIN_FEE: i64 = 40_000_000;
pub const DAILY_BUDGET: i64 = 2_000_000_000; // 200 XLM
/// Kept for paying: whatever else is called, 40 XLM a day stay for `pay_application`.
const KEPT_FOR_PAYING: i64 = 400_000_000;
pub const CALLS_PER_MINUTE: u32 = 30;
const CALLS_PER_MINUTE_TOTAL: u32 = 120;

/// A refusal of the sponsor itself, with a code for the app.
#[derive(Debug)]
pub struct Denied {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Denied {}

fn denied(code: &'static str, message: impl Into<String>) -> anyhow::Error {
    Denied { code, message: message.into() }.into()
}

/// Counts calls per address and in total within the current minute.
#[derive(Default)]
pub struct Rate {
    minute: u64,
    calls: HashMap<String, u32>,
    total: u32,
}

impl Rate {
    pub fn take(&mut self, who: &str, now: u64) -> bool {
        if now / 60 != self.minute {
            *self = Rate { minute: now / 60, ..Rate::default() };
        }
        let own = self.calls.entry(who.to_string()).or_default();
        if *own >= CALLS_PER_MINUTE || self.total >= CALLS_PER_MINUTE_TOTAL {
            return false;
        }
        *own += 1;
        self.total += 1;
        true
    }
}

pub struct Sponsor {
    pub key: Key,
    pub rules: Rules,
    chain: Chain,
    store: Arc<Store>,
    rate: Mutex<Rate>,
    /// One transaction at a time, so that sequence numbers never collide.
    sending: tokio::sync::Mutex<()>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Sponsor {
    /// A fresh test account with test XLM. Its key exists in memory only: for the demo and the tests.
    pub async fn new(chain: Chain, store: Arc<Store>, rules: Rules) -> Result<Self> {
        let key = Key::random()?;
        chain.rpc.friendbot(&key.address).await?;
        Ok(Self::with_key(key, chain, store, rules))
    }

    /// The permanent fee account of a running service. Its key is kept in a file only the owner reads.
    /// The account is created or refilled when the network can be reached.
    pub async fn from_file(path: &Path, chain: Chain, store: Arc<Store>, rules: Rules) -> Result<Self> {
        let key = Key::from_seed(keyring::key_file(path)?);
        Ok(Self::with_key(key, chain, store, rules))
    }

    pub fn with_key(key: Key, chain: Chain, store: Arc<Store>, rules: Rules) -> Self {
        Sponsor { key, rules, chain, store, rate: Mutex::default(), sending: tokio::sync::Mutex::new(()) }
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    pub async fn submit(&self, function: HostFunction, auth: Vec<SorobanAuthorizationEntry>) -> Result<Sent> {
        self.submit_for("", function, auth).await
    }

    /// Checks, simulates with the given signatures, writes the call down, and only then sends it. `user`
    /// is empty for the service's own upkeep.
    pub async fn submit_for(
        &self,
        user: &str,
        function: HostFunction,
        auth: Vec<SorobanAuthorizationEntry>,
    ) -> Result<Sent> {
        policy::check_auth(&auth, &self.key.address).map_err(|m| denied("NOT_ALLOWED", m))?;
        let needs = policy::check_function(&function, &self.rules).map_err(|m| denied("NOT_ALLOWED", m))?;
        let who = auth
            .iter()
            .find_map(|entry| match &entry.credentials {
                SorobanCredentials::Address(c) | SorobanCredentials::AddressV2(c) => {
                    Some(c.address.to_string())
                }
                _ => None,
            })
            .unwrap_or_default();
        let limited = if user.is_empty() { who.as_str() } else { user };
        if !limited.is_empty() && !self.rate.lock().unwrap_or_else(|p| p.into_inner()).take(limited, now()) {
            return Err(denied("RATE_LIMITED", "too many calls, try again in a minute"));
        }
        let company = calls::within_limits(&self.store, user, &who, now())?;
        match needs {
            Needs::Nothing => {}
            Needs::IsSite(site) => {
                if !self.store.has_site(&site)? && !self.chain.is_site(&self.rules.factory, &site).await? {
                    return Err(denied("NOT_ALLOWED", "this contract is not a site of ours"));
                }
            }
            Needs::IsPasskeyAccount(from) => {
                if !accounts::is_account(&self.chain, &from).await? {
                    return Err(denied("NOT_ALLOWED", "only calls of a passkey account are paid for here"));
                }
            }
        }
        let call = calls::describe(&self.store, &function);
        let _turn = self.sending.lock().await;
        let sequence = tx::next_sequence(&self.chain.rpc, &self.key.address).await?;
        let op = tx::invoke_op(function, auth)?;
        let mut transaction = tx::build(&self.key, sequence, 100, vec![op])?;
        // After this the transaction can never run: a call with no answer is then surely not paid.
        let expires = now() + calls::LIFE;
        transaction.cond =
            Preconditions::Time(TimeBounds { min_time: TimePoint(0), max_time: TimePoint(expires) });
        let simulation = tx::simulate(&self.chain.rpc, &transaction, true).await?;
        let fee = tx::assemble(&mut transaction, &simulation)?;
        let ceiling = if call.function == "pay_application" { MAX_CHAIN_FEE } else { MAX_FEE };
        if fee > ceiling {
            return Err(denied(
                "FEE_TOO_HIGH",
                format!("this call would cost {fee} stroops, over the limit"),
            ));
        }
        calls::within_fees(&self.store, user, &company, fee, now())?;
        let paying = call.function == "pay_application";
        let budget = if paying { DAILY_BUDGET } else { DAILY_BUDGET - KEPT_FOR_PAYING };
        if !self.store.spend(now() / 86_400, fee, budget)? {
            return Err(denied("SPONSOR_FULL", "the fee account's budget for today is spent"));
        }
        let hash = hex::encode(tx::hash(&transaction)?);
        calls::write(&self.store, &hash, user, &company, &who, &call, fee, now(), expires)?;
        let envelope = tx::envelope(transaction, &[&self.key])?;
        let sent = tx::send(&self.chain.rpc, &envelope).await?;
        calls::settle(&self.store, &hash, sent.success)?;
        Ok(sent)
    }

    /// For our own test people: asks the network what has to be signed, signs it with their keys and
    /// pays. It passes through the same checks as a call from the app.
    pub async fn submit_signed_by(&self, function: HostFunction, signers: &[&Key]) -> Result<Sent> {
        let sequence = tx::next_sequence(&self.chain.rpc, &self.key.address).await?;
        let op = tx::invoke_op(function.clone(), vec![])?;
        let transaction = tx::build(&self.key, sequence, 100, vec![op])?;
        let mut auth = tx::simulate(&self.chain.rpc, &transaction, false).await?.auth;
        let expires = self.chain.rpc.latest_ledger().await? + 60;
        for entry in &mut auth {
            let address = match &entry.credentials {
                SorobanCredentials::Address(c) | SorobanCredentials::AddressV2(c) => c.address.to_string(),
                _ => return Err(denied("NOT_ALLOWED", "the call would need the sponsor's own right")),
            };
            let signer = signers.iter().find(|key| key.address == address).ok_or_else(|| {
                denied("NOT_ALLOWED", format!("this call needs the signature of {address}"))
            })?;
            tx::sign_auth(entry, signer, expires)?;
        }
        self.submit(function, auth).await
    }
}
