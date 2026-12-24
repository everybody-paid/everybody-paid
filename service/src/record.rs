//! The record of a site as a hash chain, the same calculation as `contracts/site/src/record.rs` and
//! `scripts/tip_reference.py`. A statement file holds the terms, every entry and the tip.

use anyhow::{bail, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use stellar_xdr::ScVal;

use crate::scval::{self, addr, i128v, u32v, u64v};

/// Accepts a number or its text, because the chain readers give text for large numbers.
fn number<'de, D: Deserializer<'de>, T: std::str::FromStr>(d: D) -> Result<T, D::Error> {
    let value = Value::deserialize(d)?;
    let text = match &value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    text.parse().map_err(|_| serde::de::Error::custom(format!("not a number: {text}")))
}

fn numbers<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i128>, D::Error> {
    #[derive(Deserialize)]
    struct One(#[serde(deserialize_with = "number")] i128);
    Ok(Vec::<One>::deserialize(d)?.into_iter().map(|one| one.0).collect())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Periods {
    #[serde(deserialize_with = "number")]
    pub certify: u64,
    #[serde(deserialize_with = "number")]
    pub answer: u64,
    #[serde(deserialize_with = "number")]
    pub decide: u64,
    #[serde(deserialize_with = "number")]
    pub object: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Terms {
    pub title: String,
    pub client: String,
    pub token: String,
    pub deed: String,
    pub adjudicators: Vec<String>,
    pub periods: Periods,
    pub min_own_bps: u32,
    pub vault: Option<String>,
}

impl Terms {
    pub fn scval(&self) -> Result<ScVal> {
        let p = &self.periods;
        scval::record(vec![
            ("title", scval::string(&self.title)?),
            ("client", addr(&self.client)?),
            ("token", addr(&self.token)?),
            ("deed", scval::hash(&self.deed)?),
            ("adjudicators", scval::vec(self.adjudicators.iter().map(|a| addr(a)).collect::<Result<_>>()?)?),
            (
                "periods",
                scval::record(vec![
                    ("certify", u64v(p.certify)),
                    ("answer", u64v(p.answer)),
                    ("decide", u64v(p.decide)),
                    ("object", u64v(p.object)),
                ])?,
            ),
            ("min_own_bps", u32v(self.min_own_bps)),
            ("vault", self.vault.as_deref().map_or(Ok(ScVal::Void), addr)?),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u32,
    #[serde(deserialize_with = "number")]
    pub at: u64,
    pub kind: String,
    pub lot: u32,
    pub by: String,
    #[serde(deserialize_with = "numbers")]
    pub amounts: Vec<i128>,
    pub doc: String,
}

impl Entry {
    pub fn amount(&self, index: usize) -> i128 {
        self.amounts.get(index).copied().unwrap_or(0)
    }

    fn scval(&self) -> Result<ScVal> {
        scval::record(vec![
            ("seq", u32v(self.seq)),
            ("at", u64v(self.at)),
            ("kind", scval::symbol(&self.kind)?),
            ("lot", u32v(self.lot)),
            ("by", addr(&self.by)?),
            ("amounts", scval::vec(self.amounts.iter().map(|a| i128v(*a)).collect())?),
            ("doc", scval::hash(&self.doc)?),
        ])
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Statement {
    #[serde(default)]
    pub about: String,
    pub network: String,
    pub site: String,
    pub terms: Terms,
    pub entries: Vec<Entry>,
    pub tip: String,
}

/// The tip after the given entries. Fails if an entry is missing or out of order.
pub fn tip(site: &str, terms: &Terms, entries: &[Entry]) -> Result<String> {
    let mut start = scval::to_bytes(&addr(site)?)?;
    start.extend(scval::to_bytes(&terms.scval()?)?);
    let mut current = Sha256::digest(&start);
    for (expected, entry) in (1u32..).zip(entries) {
        if entry.seq != expected {
            bail!("entry {expected} is missing");
        }
        let mut next = current.to_vec();
        next.extend(scval::to_bytes(&entry.scval()?)?);
        current = Sha256::digest(&next);
    }
    Ok(hex::encode(current))
}
