//! The sample anybody may press without signing in: a site on testnet with a client, a builder, an
//! electrician and a painter whose test keys this service holds. One company never sees another's key,
//! and no key of a real user is ever here. Three applications are kept waiting; the press pays them.

mod press;

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result};
use serde_json::{json, Value};
use stellar_xdr::ScVal;
use tokio::sync::Notify;

use crate::{
    config,
    funds::{self, UNIT},
    keyring, scval,
    sponsor::{now, Sponsor},
    store::Store,
    tx::{self, Key},
};

/// Builder (the two below included), electrician, painter: what each asks for, in test USDC.
pub const AMOUNTS: [i128; 3] = [100, 30, 8];
/// So that visitors cannot spend the fee account.
const PRESSES_PER_DAY: u32 = 200;
/// One caller cannot use up the day for everybody else.
const PRESSES_PER_CALLER: u32 = 20;
const SITE: &str = "sample_site";
const LAST: &str = "sample_last";

struct People<'a> {
    sponsor: &'a Sponsor,
    client: Key,
    builder: Key,
    electrician: Key,
    painter: Key,
}

#[derive(Default)]
pub struct Sample {
    ready: Mutex<bool>,
    /// One thing at a time: preparing and pressing use the same contract.
    turn: tokio::sync::Mutex<()>,
    used: Notify,
    /// The day, and the presses of each caller in it. In memory: a restart forgets, the day's limit stays.
    callers: Mutex<(u64, HashMap<IpAddr, u32>)>,
}

pub enum Press {
    Paid(Value),
    /// The next three applications are not waiting yet.
    Preparing,
    /// This caller has had their share of today.
    Enough,
    /// The day's presses are used up.
    Spent,
}

impl Sample {
    fn set(&self, ready: bool) {
        *self.ready.lock().unwrap_or_else(|p| p.into_inner()) = ready;
    }

    pub fn ready(&self) -> bool {
        *self.ready.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn pressed_today(store: &Store) -> Result<u32> {
        let counter = format!("sample_presses_{}", now() / 86_400);
        Ok(store.meta(&counter)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    /// Counts one press of this caller; `false` when they have had theirs.
    fn count(&self, caller: IpAddr) -> bool {
        let mut callers = self.callers.lock().unwrap_or_else(|p| p.into_inner());
        if callers.0 != now() / 86_400 {
            *callers = (now() / 86_400, HashMap::new());
        }
        let pressed = callers.1.entry(caller).or_default();
        if *pressed >= PRESSES_PER_CALLER {
            return false;
        }
        *pressed += 1;
        true
    }

    pub fn site(store: &Store) -> Result<Option<String>> {
        store.meta(SITE)
    }

    pub fn view(&self, store: &Store) -> Result<Value> {
        let last = store.meta(LAST)?.and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let spent = Self::pressed_today(store)? >= PRESSES_PER_DAY;
        Ok(json!({"site": Self::site(store)?, "ready": self.ready(), "spent": spent, "last": last}))
    }

    /// Makes sure the site exists and the applications wait; then sleeps until somebody has pressed.
    pub async fn keep(self: Arc<Self>, sponsor: Arc<Sponsor>, store: Arc<Store>, factory: String) {
        loop {
            let wait = match self.prepare(&sponsor, &store, &factory).await {
                Ok(()) => 600,
                Err(error) => {
                    crate::log::problem("sample", &format!("{error:#}"));
                    30
                }
            };
            tokio::select! {
                () = tokio::time::sleep(std::time::Duration::from_secs(wait)) => {}
                () = self.used.notified() => {}
            }
        }
    }

    async fn prepare(&self, sponsor: &Sponsor, store: &Store, factory: &str) -> Result<()> {
        let _turn = self.turn.lock().await;
        let people = People::of(sponsor);
        let site = match Self::site(store)? {
            Some(site) if sponsor.chain().is_site(factory, &site).await? => site,
            _ => {
                let site = people.open(factory).await?;
                store.set_meta(SITE, &site)?;
                store.commit(std::slice::from_ref(&site), &[], None)?;
                // What an older site paid says nothing about this one.
                store.set_meta(LAST, "")?;
                site
            }
        };
        // The front page shows a payment from the first visit on, so the first one is made here.
        if store.meta(LAST)?.is_none_or(|last| last.is_empty()) {
            if !people.waiting(&site).await? {
                people.apply(&site).await?;
            }
            let first = people.pay(&site).await?;
            store.set_meta(LAST, &first.to_string())?;
        }
        if !people.waiting(&site).await? {
            self.set(false);
            people.apply(&site).await?;
        }
        self.set(true);
        Ok(())
    }

    pub async fn press(&self, sponsor: &Sponsor, store: &Store, caller: IpAddr) -> Result<Press> {
        let used = Self::pressed_today(store)?;
        if used >= PRESSES_PER_DAY {
            return Ok(Press::Spent);
        }
        let Ok(_turn) = self.turn.try_lock() else { return Ok(Press::Preparing) };
        let Some(site) = Self::site(store)? else { return Ok(Press::Preparing) };
        if !self.ready() {
            return Ok(Press::Preparing);
        }
        if !self.count(caller) {
            return Ok(Press::Enough);
        }
        let counter = format!("sample_presses_{}", now() / 86_400);
        store.set_meta(&counter, &(used + 1).to_string())?;
        self.set(false);
        let paid = People::of(sponsor).pay(&site).await;
        self.used.notify_one();
        let paid = paid?;
        store.set_meta(LAST, &paid.to_string())?;
        Ok(Press::Paid(paid))
    }
}

impl<'a> People<'a> {
    fn of(sponsor: &'a Sponsor) -> Self {
        let key = |name| press::sponsor_key(sponsor, name);
        People {
            sponsor,
            client: key("client"),
            builder: key("builder"),
            electrician: key("electrician"),
            painter: key("painter"),
        }
    }

    /// Accounts, test money, the site and its three contracts. Safe to run again after a stop: a new
    /// site is made, the accounts are kept.
    async fn open(&self, factory: &str) -> Result<String> {
        let chain = self.sponsor.chain();
        for who in [&self.client, &self.builder, &self.electrician, &self.painter] {
            if tx::next_sequence(&chain.rpc, &who.address).await.is_err() {
                chain.rpc.friendbot(&who.address).await?;
            }
            funds::trust(chain, who).await?;
        }
        funds::send(chain, &self.client.address, 1_000 * UNIT).await?;
        let judge = |n: u8| press::sponsor_key(self.sponsor, &format!("judge{n}")).address;
        let engineer = press::sponsor_key(self.sponsor, "engineer").address;
        let days = |n: u64| scval::u64v(n * 86_400);
        let terms = scval::record(vec![
            ("title", scval::string("Riverside School (sample)")?),
            ("client", scval::addr(&self.client.address)?),
            ("token", scval::addr(config::USDC)?),
            ("deed", scval::hash(&keyring::sha(b"sample agreement"))?),
            ("adjudicators", scval::vec(vec![scval::addr(&judge(1))?, scval::addr(&judge(2))?])?),
            (
                "periods",
                scval::record(vec![
                    ("certify", days(14)),
                    ("answer", days(14)),
                    ("decide", days(28)),
                    ("object", days(28)),
                ])?,
            ),
            ("min_own_bps", scval::u32v(2_000)),
            ("vault", ScVal::Void),
        ])?;
        let salt = keyring::sha(format!("sample {} {}", self.client.address, now()).as_bytes());
        let args = vec![scval::hash(&salt)?, terms];
        // Asked first without sending: the address the factory will give.
        let site = chain.read(factory, "open", args.clone()).await?;
        let site = site.as_str().context("the factory named no site")?.to_string();
        self.call(factory, "open", args, &self.client).await?;

        let trades = [("Main works", &self.builder), ("Electrical", &self.electrician), ("Painting", &self.painter)];
        for (index, (label, payee)) in trades.into_iter().enumerate() {
            let lot = index as u32 + 1;
            let payer = if lot == 1 { &self.client } else { &self.builder };
            let parent = if lot == 1 { ScVal::Void } else { scval::u32v(1) };
            let offer = scval::record(vec![
                ("label", scval::string(label)?),
                ("payee", scval::addr(&payee.address)?),
                ("certifier", scval::addr(&engineer)?),
                ("rate_bps", scval::u32v(500)),
                ("first_bps", scval::u32v(5_000)),
                ("defects", days(365)),
                ("long_stop", scval::u64v(now() + 540 * 86_400)),
                ("deed", scval::hash(&keyring::sha(label.as_bytes()))?),
            ])?;
            self.call(&site, "offer_lot", vec![parent, offer], payer).await?;
            let accept = vec![scval::u32v(lot), scval::addr(&payee.address)?];
            self.call(&site, "accept_lot", accept, payee).await?;
            if lot > 1 {
                let approve = vec![scval::u32v(lot), scval::i128v(1_000_000 * UNIT)];
                self.call(&site, "approve_lot", approve, &self.client).await?;
            }
        }
        Ok(site)
    }
}
