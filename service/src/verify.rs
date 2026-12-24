//! `holdback verify statement.json`: recomputes the record from the file and compares it with the chain.

use anyhow::{bail, Result};

use crate::{
    chain::Chain,
    payment::Payment,
    record::{self, Statement},
    text::money,
    totals::Totals,
};

/// The checks that passed, as lines to print. An error names what does not hold.
pub async fn statement(chain: &Chain, factory: &str, file: &Statement) -> Result<Vec<String>> {
    if file.network != crate::config::PASSPHRASE {
        bail!("this statement is not from the Stellar test network");
    }
    let computed = record::tip(&file.site, &file.terms, &file.entries)?;
    if computed != file.tip {
        bail!("the entries do not give the hash written in the file: {computed}");
    }
    let mut report = vec![format!("{} entries recomputed, hash {computed}", file.entries.len())];
    if !chain.is_site(factory, &file.site).await? {
        bail!("{} was not opened by the factory {factory}", file.site);
    }
    report.push("the site was opened by our factory and runs its one code".into());
    let snapshot = chain.snapshot(&file.site).await?;
    let on_chain = snapshot["state"]["tip"].as_str().unwrap_or_default();
    if on_chain != computed {
        let later = snapshot["state"]["seq"].as_u64().unwrap_or(0);
        bail!(
            "the contract keeps another hash. It has {later} entries, the file has {}: \
             the file is older, incomplete or altered",
            file.entries.len()
        );
    }
    report.push("the contract keeps the same hash: no entry is missing or changed".into());
    for entry in file.entries.iter().filter(|e| e.kind == "chain_paid") {
        if !Payment::of(entry).is_some_and(|p| p.adds_up()) {
            bail!("the payment of entry {} does not add up to what the payer signed", entry.seq);
        }
    }
    let totals = Totals::of(&file.entries);
    let differences = totals.differences(&snapshot);
    if !differences.is_empty() {
        bail!("sums differ: {}", differences.join("; "));
    }
    report.push(format!(
        "sums per contract match the contract; {} are owed out of the account",
        money(totals.owed())
    ));
    Ok(report)
}
