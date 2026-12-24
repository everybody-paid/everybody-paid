//! Reading the contracts. Every read is a simulation: nothing is sent and nothing is signed.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use stellar_xdr::{HostFunction, InvokeContractArgs, ScSymbol, ScVal, VecM};

use crate::{
    record::Terms,
    rpc::Rpc,
    scval::{self, u32v},
    tx::{self, Key},
};

pub fn call(contract: &str, function: &str, args: Vec<ScVal>) -> Result<HostFunction> {
    Ok(HostFunction::InvokeContract(InvokeContractArgs {
        contract_address: scval::address(contract)?,
        function_name: ScSymbol(function.try_into()?),
        args: VecM::try_from(args)?,
    }))
}

#[derive(Clone)]
pub struct Chain {
    pub rpc: Rpc,
    /// Any address serves as the source of a simulation; this one is never used to sign.
    reader: Key,
}

impl Chain {
    pub fn new(rpc: Rpc) -> Result<Self> {
        Ok(Chain { rpc, reader: Key::random()? })
    }

    pub async fn raw(&self, contract: &str, function: &str, args: Vec<ScVal>) -> Result<ScVal> {
        let op = tx::invoke_op(call(contract, function, args)?, vec![])?;
        let transaction = tx::build(&self.reader, 1, 100, vec![op])?;
        let simulation = tx::simulate(&self.rpc, &transaction, false).await?;
        simulation.result.context("no result")
    }

    pub async fn read(&self, contract: &str, function: &str, args: Vec<ScVal>) -> Result<Value> {
        scval::plain(&self.raw(contract, function, args).await?)
    }

    pub async fn is_site(&self, factory: &str, address: &str) -> Result<bool> {
        Ok(self.read(factory, "is_site", vec![scval::addr(address)?]).await? == json!(true))
    }

    pub async fn balance(&self, token: &str, address: &str) -> Result<i128> {
        let value = self.read(token, "balance", vec![scval::addr(address)?]).await?;
        Ok(value.as_str().context("no balance")?.parse()?)
    }

    pub async fn terms(&self, site: &str) -> Result<Terms> {
        Ok(serde_json::from_value(self.read(site, "terms", vec![]).await?)?)
    }

    /// Everything a site says about itself: terms, state, client, lots, cases, proposals, account.
    pub async fn snapshot(&self, site: &str) -> Result<Value> {
        let terms = self.read(site, "terms", vec![]).await?;
        let state = self.read(site, "site", vec![]).await?;
        let client = self.read(site, "client", vec![]).await?;
        let health = self.read(site, "health", vec![]).await?;
        let count = |name: &str| state[name].as_u64().unwrap_or(0) as u32;
        let mut lots = Vec::new();
        while (lots.len() as u32) < count("lots") {
            let from = lots.len() as u32 + 1;
            match self.read(site, "lots", vec![u32v(from), u32v(20)]).await? {
                Value::Array(page) if !page.is_empty() => lots.extend(page),
                _ => bail!("lot {from} of {site} cannot be read"),
            }
        }
        let mut cases = Vec::new();
        for id in 1..=count("cases") {
            cases.push(self.read(site, "case", vec![u32v(id)]).await?);
        }
        let mut proposals = Vec::new();
        for id in 1..=count("changes") {
            proposals.push(self.read(site, "proposal", vec![u32v(id)]).await?);
        }
        Ok(json!({
            "site": site, "terms": terms, "state": state, "client": client, "health": health,
            "lots": lots, "cases": cases, "proposals": proposals,
        }))
    }
}
