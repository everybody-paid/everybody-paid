//! The people of the demo: test keys made at the start and kept in memory, never written anywhere.

pub mod act;
pub mod story;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use anyhow::{bail, Result};
use serde_json::{json, Value};

pub use crate::funds::UNIT;
use crate::{
    chain::Chain,
    funds::{self, buy, trust},
    scval,
    sponsor::Sponsor,
    store::Store,
    tx::Key,
};

pub const PEOPLE: [&str; 6] = ["client", "main", "electrician", "engineer", "judge1", "judge2"];

pub struct Demo {
    pub people: HashMap<&'static str, Key>,
    pub sponsor: Arc<Sponsor>,
    pub chain: Chain,
    pub store: Arc<Store>,
    /// The site of this run and the step the story has reached.
    pub progress: Mutex<(Option<String>, String)>,
}

impl Demo {
    /// Makes the people, gives them test XLM, and the client 1,000 test USDC.
    pub async fn set_up(chain: Chain, store: Arc<Store>, sponsor: Arc<Sponsor>) -> Result<Self> {
        let people =
            PEOPLE.iter().map(|name| Ok((*name, Key::random()?))).collect::<Result<HashMap<_, _>>>()?;
        let rpc = &chain.rpc;
        let by = |name: &str| people[name].address.clone();
        let addresses: Vec<String> = PEOPLE.iter().map(|n| by(n)).collect();
        tokio::try_join!(
            rpc.friendbot(&addresses[0]),
            rpc.friendbot(&addresses[1]),
            rpc.friendbot(&addresses[2]),
            rpc.friendbot(&addresses[3]),
            rpc.friendbot(&addresses[4]),
            rpc.friendbot(&addresses[5]),
        )?;
        tokio::try_join!(
            trust(&chain, &people["client"]),
            trust(&chain, &people["main"]),
            trust(&chain, &people["electrician"]),
        )?;
        buy(&chain, &people["client"], 1_000 * UNIT).await?;
        let progress = Mutex::new((None, "people ready".to_string()));
        Ok(Demo { people, sponsor, chain, store, progress })
    }

    pub fn address(&self, name: &str) -> String {
        self.people.get(name).map(|k| k.address.clone()).unwrap_or_default()
    }

    pub fn state(&self) -> Value {
        let (site, step) = self.progress.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let people: serde_json::Map<String, Value> =
            PEOPLE.iter().map(|n| (n.to_string(), json!(self.address(n)))).collect();
        json!({"site": site, "step": step, "people": people, "seconds_per_day": 1})
    }

    pub fn at_step(&self, step: &str) {
        self.progress.lock().unwrap_or_else(|p| p.into_inner()).1 = step.to_string();
    }

    /// Sends 1,000 test USDC to an address, once.
    pub async fn fund(&self, address: &str) -> Result<String> {
        scval::address(address)?;
        let what = format!("funded {address}");
        if self.store.done_at(&what)?.is_some() {
            bail!("this address has had its test money");
        }
        self.store.mark_done(&what, crate::sponsor::now())?;
        funds::send(&self.chain, address, 1_000 * UNIT).await
    }
}
