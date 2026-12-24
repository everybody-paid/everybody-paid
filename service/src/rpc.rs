//! A small JSON-RPC client for the Stellar RPC server, plus friendbot.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use stellar_xdr::{LedgerEntryData, LedgerKey, Limits, ReadXdr, WriteXdr};

use crate::config::{FRIENDBOT, PASSPHRASE};

#[derive(Clone)]
pub struct Rpc {
    url: String,
    http: reqwest::Client,
}

impl Rpc {
    pub fn new(url: &str) -> Result<Self> {
        let http =
            reqwest::Client::builder().timeout(Duration::from_secs(40)).user_agent("holdback").build()?;
        Ok(Rpc { url: url.to_string(), http })
    }

    fn urls(&self) -> impl Iterator<Item = &str> {
        self.url.split(',').map(str::trim).filter(|u| !u.is_empty())
    }

    /// Calls a method. When a server cannot be reached the next one is asked; every method we call either
    /// reads, or (sendTransaction) is safe to repeat because a transaction runs at most once.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut last = anyhow!("no server configured");
        for attempt in 0..3u64 {
            tokio::time::sleep(Duration::from_secs(attempt * 2)).await;
            for url in self.urls() {
                match self.http.post(url).json(&body).send().await {
                    Ok(answer) if answer.status().is_success() => {
                        let mut value: Value = match answer.json().await {
                            Ok(value) => value,
                            Err(error) => {
                                last = anyhow!("{method}: {error}");
                                continue;
                            }
                        };
                        if let Some(error) = value.get("error") {
                            bail!("{method}: {}", error["message"].as_str().unwrap_or("unknown error"));
                        }
                        return Ok(value["result"].take());
                    }
                    Ok(answer) => last = anyhow!("{method}: HTTP {}", answer.status()),
                    Err(error) => last = anyhow!("{method}: {error}"),
                }
            }
        }
        Err(last.context("Stellar's test network does not answer"))
    }

    /// Refuses to work with anything but the test network: every server that answers must be on it.
    pub async fn require_testnet(&self) -> Result<()> {
        let mut answered = 0;
        for url in self.urls() {
            let one = Rpc { url: url.to_string(), http: self.http.clone() };
            let Ok(network) = one.call("getNetwork", json!({})).await else { continue };
            if network["passphrase"].as_str() != Some(PASSPHRASE) {
                bail!("this service works on the Stellar test network only");
            }
            answered += 1;
        }
        if answered == 0 {
            bail!("no RPC server of the test network answers");
        }
        Ok(())
    }

    pub async fn latest_ledger(&self) -> Result<u32> {
        let result = self.call("getLatestLedger", json!({})).await?;
        Ok(result["sequence"].as_u64().context("no ledger number")? as u32)
    }

    pub async fn ledger_entry(&self, key: &LedgerKey) -> Result<Option<LedgerEntryData>> {
        let result =
            self.call("getLedgerEntries", json!({"keys": [key.to_xdr_base64(Limits::none())?]})).await?;
        match result["entries"].get(0).and_then(|e| e["xdr"].as_str()) {
            Some(xdr) => Ok(Some(LedgerEntryData::from_xdr_base64(xdr, Limits::none())?)),
            None => Ok(None),
        }
    }

    /// Those of up to 200 keys that exist.
    pub async fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<Vec<LedgerEntryData>> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let keys = keys.iter().map(|k| k.to_xdr_base64(Limits::none())).collect::<Result<Vec<_>, _>>()?;
        let result = self.call("getLedgerEntries", json!({"keys": keys})).await?;
        result["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["xdr"].as_str())
            .map(|xdr| Ok(LedgerEntryData::from_xdr_base64(xdr, Limits::none())?))
            .collect()
    }

    /// Creates and funds a test account. Friendbot gives test money only.
    pub async fn friendbot(&self, address: &str) -> Result<()> {
        let url = format!("{FRIENDBOT}/?addr={address}");
        for attempt in 0..4u64 {
            tokio::time::sleep(Duration::from_secs(attempt * 3)).await;
            match self.http.get(&url).send().await {
                Ok(answer) if answer.status().is_success() => return Ok(()),
                _ => {}
            }
        }
        bail!("friendbot does not answer")
    }
}
