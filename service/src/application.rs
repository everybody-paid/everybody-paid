//! Applications for payment as the ledger holds them (docs/INTERFACES.md, section 2.1). There is at most
//! one for each lot. It is read from the site's storage together with the rest of the site; whether it is
//! still alive follows from the lot's invoice number, the record and the time.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use stellar_xdr::{ContractDataDurability, LedgerEntryData, LedgerKey, LedgerKeyContractData, ScVal};

use crate::{
    record::Entry,
    rpc::Rpc,
    scval::{self, u32v},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub lot: u32,
    pub digest: String,
}

/// Amounts are text in the smallest unit, as everywhere in JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Application {
    pub lot: u32,
    pub number: u32,
    pub gross: String,
    pub least: String,
    pub early_fee_bps: u32,
    pub valid_until: u64,
    pub shares: Vec<Share>,
    pub left_out: Vec<u32>,
    pub count: u32,
    pub doc: String,
    pub digest: String,
    pub sold_to: Option<String>,
    /// False once withdrawn or sent back.
    pub open: bool,
    /// `waiting`, `paid`, `withdrawn` or `returned`. Running out is a matter of the time.
    pub state: String,
}

impl Application {
    /// What is kept in the contract, read into plain JSON.
    fn read(lot: u32, value: &Value) -> Option<Self> {
        let text = |name: &str| value[name].as_str().map(String::from);
        let small = |name: &str| value[name].as_u64().and_then(|n| u32::try_from(n).ok());
        let shares = value["shares"]
            .as_array()?
            .iter()
            .map(|pair| {
                Some(Share { lot: u32::try_from(pair[0].as_u64()?).ok()?, digest: pair[1].as_str()?.into() })
            })
            .collect::<Option<Vec<_>>>()?;
        let left_out = value["left_out"]
            .as_array()?
            .iter()
            .map(|n| n.as_u64().and_then(|n| u32::try_from(n).ok()))
            .collect::<Option<Vec<_>>>()?;
        Some(Application {
            lot,
            number: small("number")?,
            gross: text("gross")?,
            least: text("least")?,
            early_fee_bps: small("early_fee_bps")?,
            valid_until: text("valid_until")?.parse().ok()?,
            shares,
            left_out,
            count: small("count")?,
            doc: text("doc")?,
            digest: text("digest")?,
            sold_to: text("sold_to"),
            open: value["open"].as_bool()?,
            state: "waiting".into(),
        })
    }

    pub fn live(&self, now: u64) -> bool {
        self.state == "waiting" && now < self.valid_until
    }

    /// `waiting`, `paid`, `withdrawn`, `returned` or `expired`.
    pub fn state_at(&self, now: u64) -> &str {
        if self.state == "waiting" && now >= self.valid_until {
            "expired"
        } else {
            &self.state
        }
    }

    pub fn gross(&self) -> i128 {
        self.gross.parse().unwrap_or(0)
    }

    pub fn least(&self) -> i128 {
        self.least.parse().unwrap_or(0)
    }

    pub fn includes(&self, lot: u32) -> bool {
        self.shares.iter().any(|s| s.lot == lot)
    }

    /// Paid by the invoice counter of the lot, closed by its own flag.
    fn settle(&mut self, invoices: u64, entries: &[Entry]) {
        // Which of the two closed it is said by the record.
        let returned = || {
            let last = entries.iter().rev().find(|e| {
                e.lot == self.lot
                    && matches!(e.kind.as_str(), "application_withdrawn" | "application_returned")
            });
            last.is_some_and(|e| e.kind == "application_returned")
        };
        self.state = match (invoices >= u64::from(self.number), self.open) {
            (true, _) => "paid",
            (false, true) => "waiting",
            (false, false) if returned() => "returned",
            (false, false) => "withdrawn",
        }
        .into();
    }
}

/// The key `Key::App(lot)` of a site's persistent storage.
fn key(site: &str, lot: u32) -> Result<LedgerKey> {
    Ok(LedgerKey::ContractData(LedgerKeyContractData {
        contract: scval::address(site)?,
        key: scval::vec(vec![scval::symbol("App")?, u32v(lot)])?,
        durability: ContractDataDurability::Persistent,
    }))
}

fn lot_of_key(key: &ScVal) -> Option<u32> {
    let ScVal::Vec(Some(parts)) = key else { return None };
    match parts.0.get(1) {
        Some(ScVal::U32(lot)) => Some(*lot),
        _ => None,
    }
}

/// The applications of all lots of a snapshot, settled against the record. One request for 200 lots.
pub async fn read(rpc: &Rpc, site: &str, snapshot: &Value, entries: &[Entry]) -> Result<Vec<Application>> {
    let lots: BTreeMap<u32, u64> = snapshot["lots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| Some((u32::try_from(l["id"].as_u64()?).ok()?, l["invoices"].as_u64().unwrap_or(0))))
        .collect();
    let keys = lots.keys().map(|lot| key(site, *lot)).collect::<Result<Vec<_>>>()?;
    let mut found = BTreeMap::new();
    for some in keys.chunks(200) {
        for data in rpc.ledger_entries(some).await? {
            let LedgerEntryData::ContractData(data) = data else { continue };
            let lot = lot_of_key(&data.key).context("an entry that was not asked for")?;
            let value = scval::plain(&data.val)?;
            let Some(mut one) = Application::read(lot, &value) else {
                crate::log::problem("applications", "an application that cannot be read");
                continue;
            };
            one.settle(lots.get(&lot).copied().unwrap_or(0), entries);
            found.insert(lot, one);
        }
    }
    Ok(found.into_values().collect())
}

/// The applications a stored snapshot carries.
pub fn of(snapshot: &Value) -> Vec<Application> {
    serde_json::from_value(snapshot["applications"].clone()).unwrap_or_default()
}

/// The live application above that lists `lot`, which locks it: it is paid from there.
pub fn locked_by<'a>(
    all: &'a [Application],
    parent: Option<u32>,
    lot: u32,
    now: u64,
) -> Option<&'a Application> {
    all.iter().find(|a| Some(a.lot) == parent && a.live(now) && a.includes(lot))
}
