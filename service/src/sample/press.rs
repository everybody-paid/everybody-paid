//! One press of the sample: three applications for payment are kept waiting, and whoever visits the front
//! page may pay them. Real calls on testnet, signed by test keys that never leave this service.

use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use stellar_xdr::ScVal;

use super::{People, AMOUNTS};
use crate::{
    chain,
    funds::{self, UNIT},
    keyring, scval,
    sponsor::{now, Sponsor},
    tx::{Key, Sent},
};

/// Below this the client gets more test money before the next round.
const LOW: i128 = 200 * UNIT;

impl People<'_> {
    pub(super) async fn call(&self, site: &str, function: &str, args: Vec<ScVal>, by: &Key) -> Result<Sent> {
        let sent = self.sponsor.submit_signed_by(chain::call(site, function, args)?, &[by]).await?;
        ensure!(sent.success, "{function} failed on the chain, tx {}", sent.hash);
        Ok(sent)
    }

    async fn application(&self, site: &str, lot: u32) -> Result<Value> {
        self.sponsor.chain().read(site, "application", vec![scval::u32v(lot)]).await
    }

    /// Whether the three applications are waiting and stay valid for another hour.
    pub(super) async fn waiting(&self, site: &str) -> Result<bool> {
        let state = self.sponsor.chain().read(site, "lots", vec![scval::u32v(1), scval::u32v(3)]).await?;
        let Ok(top) = self.application(site, 1).await else { return Ok(false) };
        let number = state[0]["invoices"].as_u64().unwrap_or(0) + 1;
        let valid: u64 = top["valid_until"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0);
        Ok(top["open"] == json!(true) && top["number"].as_u64() == Some(number) && valid > now() + 3_600)
    }

    /// The electrician and the painter apply, then the builder with their shares inside his own.
    pub(super) async fn apply(&self, site: &str) -> Result<()> {
        let chain = self.sponsor.chain();
        if chain.balance(crate::config::USDC, &self.client.address).await? < LOW {
            funds::send(chain, &self.client.address, 1_000 * UNIT).await?;
        }
        // One end for all three: an application may never outlast a share inside it.
        let until = now() + 30 * 86_400;
        let mut shares = Vec::new();
        for (lot, who) in [(2, &self.electrician), (3, &self.painter)] {
            let asked = AMOUNTS[lot as usize - 1] * UNIT;
            self.request(site, lot, asked, Vec::new(), until, who).await?;
            let digest = self.application(site, lot).await?;
            let digest = scval::hash(digest["digest"].as_str().context("no digest")?)?;
            shares.push(scval::vec(vec![scval::u32v(lot), digest])?);
        }
        self.request(site, 1, AMOUNTS[0] * UNIT, shares, until, &self.builder).await
    }

    async fn request(
        &self,
        site: &str,
        lot: u32,
        gross: i128,
        shares: Vec<ScVal>,
        until: u64,
        by: &Key,
    ) -> Result<()> {
        let paper = keyring::sha(format!("sample application, lot {lot}, {}", now()).as_bytes());
        let request = scval::record(vec![
            ("gross", scval::i128v(gross)),
            ("least", scval::i128v(0)),
            ("early_fee_bps", scval::u32v(0)),
            ("valid_until", scval::u64v(until)),
            ("shares", scval::vec(shares)?),
            ("left_out", scval::vec(Vec::new())?),
            ("doc", scval::hash(&paper)?),
        ])?;
        self.call(site, "apply_payment", vec![scval::u32v(lot), request], by).await?;
        Ok(())
    }

    /// What the builder, the electrician and the painter hold, in that order.
    async fn wallets(&self) -> Result<[String; 3]> {
        let of = |who: &Key| {
            let address = who.address.clone();
            async move { self.sponsor.chain().balance(crate::config::USDC, &address).await.map(|v| v.to_string()) }
        };
        let (a, b, c) = tokio::try_join!(of(&self.builder), of(&self.electrician), of(&self.painter))?;
        Ok([a, b, c])
    }

    /// The one signature of the client. Returns what was paid, read from the chain.
    pub(super) async fn pay(&self, site: &str) -> Result<Value> {
        if !self.waiting(site).await? {
            bail!("nothing is waiting to be paid");
        }
        let chain = self.sponsor.chain();
        let digest = self.application(site, 1).await?["digest"].clone();
        let digest = scval::hash(digest.as_str().context("no digest")?)?;
        let parts = chain.read(site, "quote", vec![scval::u32v(1)]).await?;
        let before = self.wallets().await?;
        let sent = self.call(site, "pay_application", vec![scval::u32v(1), digest], &self.client).await?;
        let state = chain.read(site, "site", vec![]).await?;
        // The payment has happened: a balance that cannot be read must not turn it into a failure.
        let after = self.wallets().await.ok();
        let wallets = after.map(|after| json!({"before": before, "after": after}));
        Ok(json!({"seq": state["seq"], "tx": sent.hash, "at": now(), "companies": parts, "wallets": wallets}))
    }
}

pub(super) fn sponsor_key(sponsor: &Sponsor, name: &str) -> Key {
    sponsor.key.derived(&format!("sample:{name}"))
}
