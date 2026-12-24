//! `POST /v1/demo/act`: signs one call of a site with the test key of a demo person.

use anyhow::{bail, Context, Result};
use serde_json::Value;
use stellar_xdr::ScVal;

use super::Demo;
use crate::{chain, scval, tx::Sent};

fn text<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    args[name].as_str().with_context(|| format!("{name} is missing"))
}

fn number<T: std::str::FromStr>(args: &Value, name: &str) -> Result<T> {
    let value = match &args[name] {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    value.parse().ok().with_context(|| format!("{name} is not a number"))
}

fn doc(args: &Value) -> Result<ScVal> {
    scval::hash(args["doc"].as_str().unwrap_or(&"0".repeat(64)))
}

fn lot_terms(t: &Value) -> Result<ScVal> {
    scval::record(vec![
        ("label", scval::string(text(t, "label")?)?),
        ("payee", scval::addr(text(t, "payee")?)?),
        ("certifier", scval::addr(text(t, "certifier")?)?),
        ("rate_bps", scval::u32v(number(t, "rate_bps")?)),
        ("first_bps", scval::u32v(number(t, "first_bps")?)),
        ("defects", scval::u64v(number(t, "defects")?)),
        ("long_stop", scval::u64v(number(t, "long_stop")?)),
        ("deed", scval::hash(text(t, "deed")?)?),
    ])
}

/// A change in the form the contract expects: `["LongStop", lot, date]` and so on.
fn change(c: &Value) -> Result<ScVal> {
    let at = |i: usize| c[i].as_str().map(str::to_string).unwrap_or_else(|| c[i].to_string());
    let kind = c[0].as_str().context("change kind is missing")?;
    let mut items = vec![scval::symbol(kind)?];
    match kind {
        "LongStop" => items.extend([scval::u32v(at(1).parse()?), scval::u64v(at(2).parse()?)]),
        "Certifier" | "Payee" => items.extend([scval::u32v(at(1).parse()?), scval::addr(&at(2))?]),
        "Client" => items.push(scval::addr(&at(1))?),
        other => bail!("unknown change {other}"),
    }
    scval::vec(items)
}

/// The arguments of a function, in the order of the contract.
pub fn arguments(call: &str, args: &Value) -> Result<Vec<ScVal>> {
    let lot = || Ok::<_, anyhow::Error>(scval::u32v(number(args, "lot")?));
    let case = || Ok::<_, anyhow::Error>(scval::u32v(number(args, "case")?));
    let amount = |name: &str| Ok::<_, anyhow::Error>(scval::i128v(number(args, name)?));
    Ok(match call {
        "offer_lot" => {
            let parent = match args["parent"] {
                Value::Null => ScVal::Void,
                _ => scval::u32v(number(args, "parent")?),
            };
            vec![parent, lot_terms(&args["terms"])?]
        }
        "withdraw_offer" | "release" | "touch" => vec![lot()?],
        "approve_lot" => vec![lot()?, amount("limit")?],
        "accept_lot" => vec![lot()?, scval::addr(text(args, "payout")?)?],
        "set_payout" => vec![lot()?, scval::addr(text(args, "to")?)?],
        "pay_invoice" => {
            vec![lot()?, scval::u32v(number(args, "number")?), amount("gross")?, doc(args)?]
        }
        "apply_completion" | "certify" | "reject" | "contest_rejection" => vec![lot()?, doc(args)?],
        "decide_completion" => vec![case()?, ScVal::Bool(number(args, "complete")?), doc(args)?],
        "claim" => vec![lot()?, scval::addr(text(args, "by")?)?, amount("amount")?, doc(args)?],
        "answer" => vec![case()?, amount("accept")?, doc(args)?],
        "withdraw_claim" => vec![case()?],
        "decide_claim" => vec![case()?, amount("award")?, doc(args)?],
        "refund" => vec![lot()?, amount("amount")?, doc(args)?],
        "propose" => vec![scval::addr(text(args, "by")?)?, change(&args["change"])?, doc(args)?],
        "agree" | "object" => vec![scval::addr(text(args, "by")?)?, scval::u32v(number(args, "change")?)],
        "execute" => vec![scval::u32v(number(args, "change")?)],
        other => bail!("there is no function {other}"),
    })
}

impl Demo {
    pub async fn act(&self, person: &str, call: &str, args: &Value) -> Result<Sent> {
        let key = self.people.get(person).with_context(|| format!("there is no {person} in the demo"))?;
        let site = match args["site"].as_str() {
            Some(site) => site.to_string(),
            None => self.state()["site"].as_str().context("the demo has no site yet")?.to_string(),
        };
        let function = chain::call(&site, call, arguments(call, args)?)?;
        self.sponsor.submit_signed_by(function, &[key]).await
    }
}
