//! Test money. A throwaway account buys test USDC with friendbot's test XLM on the testnet exchange and
//! passes it on, so no faucet and no key of ours is needed.

use anyhow::{bail, Context, Result};
use stellar_xdr::{
    AlphaNum4, Asset, AssetCode4, ChangeTrustAsset, ChangeTrustOp, Operation, OperationBody,
    PathPaymentStrictReceiveOp, VecM,
};

use crate::{
    chain::{self, Chain},
    config::{USDC, USDC_ISSUER},
    scval,
    tx::{self, Key},
};

pub const UNIT: i128 = 10_000_000;

fn usdc() -> Result<Asset> {
    Ok(Asset::CreditAlphanum4(AlphaNum4 {
        asset_code: AssetCode4(*b"USDC"),
        issuer: scval::account_id(USDC_ISSUER)?,
    }))
}

/// Trusts the test USDC. A classic account needs this before it can hold any.
pub async fn trust(chain: &Chain, who: &Key) -> Result<tx::Sent> {
    let line = match usdc()? {
        Asset::CreditAlphanum4(a) => ChangeTrustAsset::CreditAlphanum4(a),
        _ => bail!("unexpected asset"),
    };
    let body = OperationBody::ChangeTrust(ChangeTrustOp { line, limit: i64::MAX });
    tx::classic(&chain.rpc, who, vec![Operation { source_account: None, body }]).await
}

pub async fn buy(chain: &Chain, who: &Key, amount: i128) -> Result<tx::Sent> {
    let body = OperationBody::PathPaymentStrictReceive(PathPaymentStrictReceiveOp {
        send_asset: Asset::Native,
        send_max: 5_000 * UNIT as i64,
        destination: who.address.parse().map_err(|_| anyhow::anyhow!("bad address"))?,
        dest_asset: usdc()?,
        dest_amount: i64::try_from(amount)?,
        path: VecM::default(),
    });
    tx::classic(&chain.rpc, who, vec![Operation { source_account: None, body }])
        .await
        .context("buying test USDC failed: the testnet exchange may have run out")
}

/// A call that its own source account signs and pays.
async fn send_own(
    chain: &Chain,
    who: &Key,
    contract: &str,
    function: &str,
    args: Vec<stellar_xdr::ScVal>,
) -> Result<tx::Sent> {
    let rpc = &chain.rpc;
    let sequence = tx::next_sequence(rpc, &who.address).await?;
    let call = chain::call(contract, function, args)?;
    let first = tx::build(who, sequence, 100, vec![tx::invoke_op(call.clone(), vec![])?])?;
    let auth = tx::simulate(rpc, &first, false).await?.auth;
    let mut transaction = tx::build(who, sequence, 100, vec![tx::invoke_op(call, auth)?])?;
    let simulation = tx::simulate(rpc, &transaction, false).await?;
    tx::assemble(&mut transaction, &simulation)?;
    tx::send(rpc, &tx::envelope(transaction, &[who])?).await
}

/// Sends `amount` test USDC to an address. Returns the transaction.
pub async fn send(chain: &Chain, address: &str, amount: i128) -> Result<String> {
    scval::address(address)?;
    let bank = Key::random()?;
    chain.rpc.friendbot(&bank.address).await?;
    trust(chain, &bank).await?;
    buy(chain, &bank, amount).await?;
    let args = vec![scval::addr(&bank.address)?, scval::addr(address)?, scval::i128v(amount)];
    let sent = send_own(chain, &bank, USDC, "transfer", args).await?;
    if !sent.success {
        bail!("the transfer failed, tx {}", sent.hash);
    }
    Ok(sent.hash)
}
