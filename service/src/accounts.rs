//! What the service asks the chain about a company's passkey account.

use anyhow::Result;
use serde_json::{json, Value};
use stellar_xdr::{
    ContractDataDurability, ContractExecutable, LedgerEntryData, LedgerKey, LedgerKeyContractData, ScVal,
};

use crate::{
    chain::Chain,
    config::{ACCOUNT_WASM, WEBAUTHN_VERIFIER},
    scval,
    tx::Refused,
};

/// A contract that runs the one account code.
pub async fn is_account(chain: &Chain, address: &str) -> Result<bool> {
    if !address.starts_with('C') || scval::address(address).is_err() {
        return Ok(false);
    }
    let key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: scval::address(address)?,
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    });
    Ok(matches!(
        chain.rpc.ledger_entry(&key).await?,
        Some(LedgerEntryData::ContractData(data)) if matches!(&data.val,
            ScVal::ContractInstance(i) if matches!(&i.executable,
                ContractExecutable::Wasm(hash) if hex::encode(hash.0) == ACCOUNT_WASM))
    ))
}

/// Whether the context rule holds exactly this one passkey of our verifier. The key data on the chain is
/// the public key followed by the credential id.
pub fn holds(rule: &Value, public_key: &str, credential: &[u8]) -> bool {
    let data = format!("{public_key}{}", hex::encode(credential));
    rule["signers"].as_array().is_some_and(|signers| {
        signers.len() == 1 && signers[0] == json!(["External", WEBAUTHN_VERIFIER, data])
    }) && rule["policies"].as_array().is_none_or(Vec::is_empty)
        && rule["valid_until"].is_null()
}

/// The rule with that number, or `None` if the account has no such rule.
pub async fn rule(chain: &Chain, account: &str, id: u32) -> Result<Option<Value>> {
    match chain.read(account, "get_context_rule", vec![scval::u32v(id)]).await {
        Ok(rule) => Ok(Some(rule)),
        Err(error) if error.downcast_ref::<Refused>().is_some_and(|r| r.contract_error.is_some()) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_counts_only_with_this_one_key_and_nothing_else() {
        let signer = json!(["External", WEBAUTHN_VERIFIER, "04aa0102"]);
        let rule = json!({"signers": [signer], "policies": [], "valid_until": null});
        assert!(holds(&rule, "04aa", &[1, 2]));
        assert!(!holds(&rule, "04aa", &[1]));
        let two = json!({"signers": [signer, signer], "policies": [], "valid_until": null});
        assert!(!holds(&two, "04aa", &[1, 2]));
        let ends = json!({"signers": [signer], "policies": [], "valid_until": 5});
        assert!(!holds(&ends, "04aa", &[1, 2]));
    }
}
