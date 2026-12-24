//! Keeping the fee account funded. Friendbot only creates accounts, so a refill makes a throwaway account
//! with friendbot's test money and merges it into ours.

use anyhow::{bail, Result};
use stellar_xdr::{LedgerEntryData, LedgerKey, LedgerKeyAccount, Operation, OperationBody};

use super::Sponsor;
use crate::{
    chain::Chain,
    scval,
    tx::{self, Key},
};

const XLM: i64 = 10_000_000;
/// Below this the account is filled again.
pub const REFILL_BELOW: i64 = 1_000 * XLM;
/// Below this an alarm goes out: about 50 new sites are left.
pub const ALARM_BELOW: i64 = 500 * XLM;

async fn balance(chain: &Chain, address: &str) -> Result<Option<i64>> {
    let key = LedgerKey::Account(LedgerKeyAccount { account_id: scval::account_id(address)? });
    Ok(match chain.rpc.ledger_entry(&key).await? {
        Some(LedgerEntryData::Account(account)) => Some(account.balance),
        None => None,
        _ => bail!("not an account"),
    })
}

impl Sponsor {
    /// Creates or refills the account if needed. Returns the balance in stroops.
    pub async fn keep_funded(&self) -> Result<i64> {
        let Some(have) = balance(&self.chain, &self.key.address).await? else {
            self.chain.rpc.friendbot(&self.key.address).await?;
            return Ok(balance(&self.chain, &self.key.address).await?.unwrap_or(0));
        };
        if have >= REFILL_BELOW {
            return Ok(have);
        }
        let donor = Key::random()?;
        self.chain.rpc.friendbot(&donor.address).await?;
        let mine = self.key.address.parse().map_err(|_| anyhow::anyhow!("bad address"))?;
        let merge = Operation { source_account: None, body: OperationBody::AccountMerge(mine) };
        tx::classic(&self.chain.rpc, &donor, vec![merge]).await?;
        Ok(balance(&self.chain, &self.key.address).await?.unwrap_or(have))
    }
}
