//! The story of `docs/STORY.md`, played on testnet. One day of the story lasts one second.

use std::{path::Path, time::Duration};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use stellar_xdr::ScVal;

use super::{Demo, UNIT};
use crate::{
    chain, config, follow, papers,
    record::Statement,
    scval,
    sponsor::now,
    text::{date, money},
    verify,
};

const CERTIFY: u64 = 28;
const DECIDE: u64 = 28;
const DEFECTS: u64 = 90;

fn document(name: &str) -> String {
    hex::encode(Sha256::digest(format!("Holdback test document: {name}")))
}

fn link(tx: &str) -> String {
    format!("{}/tx/{tx}", config::EXPLORER)
}

struct Run<'a> {
    demo: &'a Demo,
    site: String,
    /// The network's clock minus ours, in seconds.
    skew: i64,
}

impl Run<'_> {
    /// One signed call, paid by the sponsor. Prints the line and the link.
    async fn step(&mut self, what: &str, who: &str, call: &str, args: Value) -> Result<String> {
        self.demo.at_step(what);
        let mut args = args;
        args["site"] = json!(self.site);
        let sent = if who.is_empty() {
            let function = chain::call(&self.site, call, super::act::arguments(call, &args)?)?;
            self.demo.sponsor.submit(function, vec![]).await
        } else {
            self.demo.act(who, call, &args).await
        }
        .with_context(|| what.to_string())?;
        if !sent.success {
            bail!("{what}: the transaction failed, {}", link(&sent.hash));
        }
        self.skew = sent.ledger_time as i64 - now() as i64;
        println!("  {what}\n      {}", link(&sent.hash));
        Ok(sent.hash)
    }

    /// Shows that the network refuses a call. Simulated: nothing is sent.
    async fn refused(&self, what: &str, who: &str, call: &str, args: Value) -> Result<()> {
        match self.demo.act(who, call, &args).await {
            Ok(_) => bail!("{what}: this should have been refused"),
            Err(error) => {
                println!("  {what}\n      refused in simulation, nothing sent: {}", short(&error));
                Ok(())
            }
        }
    }

    async fn lot(&self, id: u32) -> Result<Value> {
        self.demo.chain.read(&self.site, "lot", vec![scval::u32v(id)]).await
    }

    async fn wait_until(&self, moment: u64, why: &str) {
        let left = moment as i64 + 6 - (now() as i64 + self.skew);
        if left > 0 {
            println!("  ... {why}: {left} days (seconds) pass");
            tokio::time::sleep(Duration::from_secs(left as u64)).await;
        }
    }
}

fn short(error: &anyhow::Error) -> String {
    let text = error.to_string();
    text.lines().next().unwrap_or_default().chars().take(160).collect()
}

fn seconds(value: &Value) -> u64 {
    value.as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn usdc(amount: i128) -> String {
    (amount * UNIT).to_string()
}

/// Opens the site through the factory, signed by the client.
pub async fn open(demo: &Demo, factory: &str) -> Result<(String, String)> {
    let terms = scval::record(vec![
        ("title", scval::string("Riverside School")?),
        ("client", scval::addr(&demo.address("client"))?),
        ("token", scval::addr(config::USDC)?),
        ("deed", scval::hash(&document("agreement of the site"))?),
        (
            "adjudicators",
            scval::vec(vec![scval::addr(&demo.address("judge1"))?, scval::addr(&demo.address("judge2"))?])?,
        ),
        (
            "periods",
            scval::record(vec![
                ("certify", scval::u64v(CERTIFY)),
                ("answer", scval::u64v(DECIDE)),
                ("decide", scval::u64v(DECIDE)),
                ("object", scval::u64v(28)),
            ])?,
        ),
        ("min_own_bps", scval::u32v(2_000)),
        ("vault", ScVal::Void),
    ])?;
    let salt = scval::hash(&document(&demo.address("client")))?;
    let call = chain::call(factory, "open", vec![salt.clone(), terms.clone()])?;
    // The address of the new site is what the simulation of this call returns.
    let site = demo.chain.raw(factory, "open", vec![salt, terms]).await?;
    let site = scval::plain(&site)?.as_str().context("no site address")?.to_string();
    let sent = demo.sponsor.submit_signed_by(call, &[&demo.people["client"]]).await?;
    if !sent.success {
        bail!("opening the site failed: {}", link(&sent.hash));
    }
    Ok((site, sent.hash))
}

fn lot_terms(demo: &Demo, label: &str, payee: &str, long_stop: u64) -> Value {
    json!({
        "label": label, "payee": demo.address(payee), "certifier": demo.address("engineer"),
        "rate_bps": 500, "first_bps": 5000, "defects": DEFECTS, "long_stop": long_stop,
        "deed": document(label),
    })
}

/// Plays the story and writes the two documents and the statement file into `out`.
pub async fn play(demo: &Demo, factory: &str, start_ledger: u32, out: &Path) -> Result<String> {
    println!("Everybody Paid, the holdback account, played on Stellar testnet. Test money. One day lasts one second.\n");
    println!("People (test keys made for this run, kept in memory only; the sponsor pays every fee below)");
    for name in super::PEOPLE {
        println!("  {name:<12} {}", demo.address(name));
    }
    let (site, tx) = open(demo, factory).await?;
    demo.progress.lock().unwrap_or_else(|p| p.into_inner()).0 = Some(site.clone());
    println!("\nSite \"Riverside School\" {site}\n      {}", link(&tx));
    let mut run = Run { demo, site: site.clone(), skew: 0 };

    let long_stop = now() + 3_600;
    let main_terms = lot_terms(demo, "main works", "main", long_stop);
    let electric_terms = lot_terms(demo, "electrical works", "electrician", long_stop);
    run.step(
        "Contract 1: client offers the main works, 5 % held back, half at completion",
        "client",
        "offer_lot",
        json!({"parent": null, "terms": main_terms}),
    )
    .await?;
    run.step(
        "Main contractor accepts",
        "main",
        "accept_lot",
        json!({"lot": 1, "payout": demo.address("main")}),
    )
    .await?;
    run.step(
        "Contract 2: main contractor offers the electrical works, same engineer",
        "main",
        "offer_lot",
        json!({"parent": 1, "terms": electric_terms}),
    )
    .await?;
    run.step(
        "Electrician accepts",
        "electrician",
        "accept_lot",
        json!({"lot": 2, "payout": demo.address("electrician")}),
    )
    .await?;
    run.step(
        "Client approves: up to 40.00 of her share may come out of the money above",
        "client",
        "approve_lot",
        json!({"lot": 2, "limit": usdc(40)}),
    )
    .await?;

    println!("\nOne deposit, two companies protected");
    run.step(
        "Client pays an invoice of 1,000.00: 950.00 to the main contractor, 50.00 stay",
        "client",
        "pay_invoice",
        json!({"lot": 1, "number": 1, "gross": usdc(1_000), "doc": document("invoice 1")}),
    )
    .await?;
    run.step(
        "Main contractor pays 600.00: 570.00 to the electrician, 30.00 set aside out of the 50.00",
        "main",
        "pay_invoice",
        json!({"lot": 2, "number": 1, "gross": usdc(600), "doc": document("invoice 2")}),
    )
    .await?;
    let (one, two) = (run.lot(1).await?, run.lot(2).await?);
    let held = |lot: &Value| seconds(&lot["held"]) as i128;
    println!(
        "  In the account {}   =   {} main contractor   +   {} electrician;  the main contractor added {}",
        money(held(&one) + held(&two)),
        money(held(&one)),
        money(held(&two)),
        money(seconds(&two["paid_in"]) as i128)
    );

    println!("\nWho tries to take or repeat what is not due");
    run.refused(
        "Main contractor pays the same invoice again",
        "main",
        "pay_invoice",
        json!({"lot": 2, "number": 1, "gross": usdc(600)}),
    )
    .await?;
    run.step(
        "Main contractor claims the electrician's 30.00",
        "main",
        "claim",
        json!({"lot": 2, "by": demo.address("main"), "amount": usdc(30), "doc": document("claim 1")}),
    )
    .await?;
    run.step(
        "She accepts nothing",
        "electrician",
        "answer",
        json!({"case": 1, "accept": "0", "doc": document("her answer")}),
    )
    .await?;
    run.refused(
        "The claimant tries to decide his own claim",
        "main",
        "decide_claim",
        json!({"site": site, "case": 1, "award": usdc(30)}),
    )
    .await?;
    run.step(
        "The first adjudicator awards nothing: 30.00 are hers again",
        "judge1",
        "decide_claim",
        json!({"case": 1, "award": "0", "doc": document("decision 1")}),
    )
    .await?;

    println!("\nThe main contractor is insolvent. From now on the demo never signs with his key again.");
    run.step(
        "Day 0: the electrician reports completion. The engineer does not answer.",
        "electrician",
        "apply_completion",
        json!({"lot": 2, "doc": document("report of completion")}),
    )
    .await?;
    let applied = seconds(&run.lot(2).await?["applied_at"]);
    run.wait_until(applied + CERTIFY, "the engineer is silent").await;
    run.step(
        "Day 28: the certificate counts as given, 15.00 to the electrician. Nobody had to sign",
        "",
        "release",
        json!({"lot": 2}),
    )
    .await?;

    println!("\nA dispute, the end, the proof");
    run.step(
        "Client claims 6.00: faulty socket",
        "client",
        "claim",
        json!({"lot": 2, "by": demo.address("client"), "amount": usdc(6), "doc": document("faulty socket")}),
    )
    .await?;
    run.step(
        "Electrician accepts 4.00, which go back to the client at once",
        "electrician",
        "answer",
        json!({"case": 2, "accept": usdc(4), "doc": document("she accepts 4")}),
    )
    .await?;
    let case = demo.chain.read(&site, "case", vec![scval::u32v(2)]).await?;
    run.wait_until(seconds(&case["contested_at"]) + DECIDE, "the first adjudicator is silent").await;
    run.step(
        "The second adjudicator is now in charge and awards 0.00: 2.00 back to the electrician",
        "judge2",
        "decide_claim",
        json!({"case": 2, "award": "0", "doc": document("decision 2")}),
    )
    .await?;
    let defects_end = seconds(&run.lot(2).await?["defects_end"]);
    run.wait_until(defects_end, "the defects period runs out").await;
    run.step("Defects period over: 11.00 to the electrician", "", "release", json!({"lot": 2})).await?;

    finish(demo, factory, start_ledger, out, &site).await?;
    Ok(site)
}

/// Checks the end state against the story, then writes and verifies the documents.
async fn finish(demo: &Demo, factory: &str, start_ledger: u32, out: &Path, site: &str) -> Result<()> {
    let chain = &demo.chain;
    let electrician = chain.balance(config::USDC, &demo.address("electrician")).await?;
    let account = chain.balance(config::USDC, site).await?;
    println!(
        "\nElectrician   570.00 + 15.00 + 11.00 = {} of 600.00 (4.00 for the socket)",
        money(electrician)
    );
    println!("Account       {} left: the main contractor's own share", money(account));
    if electrician != 596 * UNIT || account != 20 * UNIT {
        bail!(
            "the story did not end as it should: electrician {}, account {}",
            money(electrician),
            money(account)
        );
    }
    let last = chain.read(site, "last_day", vec![scval::u32v(1)]).await?;
    println!("              last day on which it is released at the latest: {}", date(seconds(&last)));

    demo.at_step("reading the record back from the network's events");
    let mut snapshot = Value::Null;
    for _ in 0..10 {
        follow::step(chain, &demo.store, factory, start_ledger).await?;
        snapshot = follow::refresh(chain, &demo.store, site).await?;
        if snapshot["complete"] == json!(true) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    if snapshot["complete"] != json!(true) {
        bail!("the record read from the events is not complete");
    }
    let entries = demo.store.entries(site, 0)?;
    let file = Statement {
        about: "Written by holdback demo".into(),
        network: config::PASSPHRASE.into(),
        site: site.into(),
        terms: serde_json::from_value(snapshot["terms"].clone())?,
        entries: entries.iter().map(|s| s.entry.clone()).collect(),
        tip: snapshot["state"]["tip"].as_str().unwrap_or_default().into(),
    };
    println!("\nRecord        {} entries, checked against the chain:", file.entries.len());
    for line in verify::statement(chain, factory, &file).await? {
        println!("              {line}");
    }
    std::fs::create_dir_all(out)?;
    let certificate =
        file.entries.iter().find(|e| e.kind == "certified_by_silence").context("no certificate")?;
    std::fs::write(out.join("statement.json"), serde_json::to_string_pretty(&file)?)?;
    let title = snapshot["terms"]["title"].as_str().unwrap_or_default();
    let view = papers::View { title, names: &|_| None, only: &|_| true };
    std::fs::write(out.join("statement.pdf"), papers::statement(&snapshot, &entries, &view)?.finish()?)?;
    let paper = papers::certificate(&snapshot, &entries, certificate.seq, &view)?.finish()?;
    std::fs::write(out.join("certificate.pdf"), paper)?;
    println!("Written       {0}/statement.pdf   {0}/certificate.pdf   {0}/statement.json", out.display());
    demo.at_step("story finished");
    Ok(())
}
