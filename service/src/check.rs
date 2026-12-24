//! `holdback check`: every stored record against its contract. The proof after a restore or after the
//! database was rebuilt from the chain: the hash, the sums of every contract and what the account holds.

use anyhow::Result;

use crate::{chain::Chain, follow, record::Entry, store::Store, text::money, totals::Totals};

#[derive(Debug, Default)]
pub struct Report {
    pub lines: Vec<String>,
    pub sites: usize,
    /// Sites whose record or sums do not agree with the contract.
    pub wrong: usize,
}

/// Reads each site anew from the chain. Nothing is sent and nothing is changed.
pub async fn all(chain: &Chain, store: &Store) -> Result<Report> {
    let mut report = Report::default();
    for row in store.sites()? {
        report.sites += 1;
        let snapshot = chain.snapshot(&row.site).await?;
        let entries: Vec<Entry> = store.entries(&row.site, 0)?.into_iter().map(|s| s.entry).collect();
        let same_hash = follow::is_complete(store, &row.site, &snapshot)?;
        let totals = Totals::of(&entries);
        let differences = totals.differences(&snapshot);
        let amount = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0i128);
        let agrees = same_hash && differences.is_empty();
        report.wrong += usize::from(!agrees);
        report.lines.push(format!(
            "{} {}: {} of {} entries, hash {}, owed {} by the contract and {} by the record, {} in the account",
            if agrees { "ok " } else { "NOT" },
            row.site,
            entries.len(),
            snapshot["state"]["seq"].as_u64().unwrap_or(0),
            if same_hash { "equal" } else { "different" },
            money(amount(&snapshot["state"]["owed"])),
            money(totals.owed()),
            money(amount(&snapshot["health"]["in_account"])),
        ));
        report.lines.extend(differences.into_iter().map(|d| format!("      {d}")));
    }
    Ok(report)
}
