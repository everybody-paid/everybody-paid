//! What the sponsor pays for, and nothing else. Pure checks: the two facts that need the network
//! (is the address a site, is the sender a passkey account) are asked by the caller.

use stellar_xdr::{
    ContractExecutable, ContractIdPreimage, HostFunction, ScVal, SorobanAuthorizationEntry,
    SorobanCredentials,
};

use crate::scval;

/// The functions of a site that change something.
pub const SITE_FUNCTIONS: [&str; 27] = [
    "offer_lot",
    "withdraw_offer",
    "accept_lot",
    "approve_lot",
    "pay_invoice",
    "apply_completion",
    "certify",
    "reject",
    "contest_rejection",
    "decide_completion",
    "claim",
    "answer",
    "withdraw_claim",
    "decide_claim",
    "release",
    "refund",
    "set_payout",
    "propose",
    "agree",
    "object",
    "execute",
    "touch",
    "apply_payment",
    "withdraw_application",
    "return_application",
    "pay_application",
    "pay_early",
];

pub struct Rules {
    pub factory: String,
    pub tokens: Vec<String>,
    pub account_wasm: String,
    pub webauthn_verifier: String,
}

/// What still has to be asked of the network before the call may be paid for.
#[derive(Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    IsSite(String),
    IsPasskeyAccount(String),
}

/// Added rules are exactly one passkey of our verifier for everything, with no policy and no expiry.
fn device_rule(function: &str, args: &[ScVal], rules: &Rules) -> Result<(), String> {
    let args: Vec<_> = args.iter().map(scval::plain).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let fits = match (function, args.as_slice()) {
        ("remove_context_rule", [id]) => id.is_u64(),
        ("add_context_rule", [context, _name, until, signers, policies]) => {
            context == &serde_json::json!(["Default"])
                && until.is_null()
                && signers.as_array().is_some_and(|s| {
                    s.len() == 1
                        && s[0][0] == "External"
                        && s[0][1] == rules.webauthn_verifier.as_str()
                        && s[0].as_array().is_some_and(|parts| parts.len() == 3)
                })
                && policies.as_object().is_some_and(serde_json::Map::is_empty)
        }
        _ => false,
    };
    if fits {
        Ok(())
    } else {
        Err("only one passkey for everything, without policy or end, can be added".into())
    }
}

fn name(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Signatures must be somebody else's: an authorisation "of the source account" would spend with the
/// sponsor's own right, and so would one in the sponsor's name.
pub fn check_auth(auth: &[SorobanAuthorizationEntry], sponsor: &str) -> Result<(), String> {
    for entry in auth {
        let address = match &entry.credentials {
            SorobanCredentials::Address(c) | SorobanCredentials::AddressV2(c) => c.address.to_string(),
            _ => return Err("only signatures of your own address are accepted".into()),
        };
        if address == sponsor {
            return Err("nothing may be signed in the sponsor's name".into());
        }
    }
    Ok(())
}

pub fn check_function(function: &HostFunction, rules: &Rules) -> Result<Needs, String> {
    match function {
        HostFunction::InvokeContract(call) => {
            let contract = call.contract_address.to_string();
            let function = name(call.function_name.0.as_slice());
            if contract == rules.factory {
                return match function.as_str() {
                    "open" => Ok(Needs::Nothing),
                    _ => Err(format!("the factory function {function} is not paid for")),
                };
            }
            if rules.tokens.contains(&contract) {
                // So that money in a passkey account is never stuck there for want of XLM.
                return match (function.as_str(), call.args.first()) {
                    ("transfer", Some(ScVal::Address(from))) if call.args.len() == 3 => {
                        Ok(Needs::IsPasskeyAccount(from.to_string()))
                    }
                    _ => Err("of a token only a transfer out of a passkey account is paid for".into()),
                };
            }
            // A company adds or removes one of its own signing devices. The account checks the signature;
            // that it is one of our accounts is asked of the network.
            if matches!(function.as_str(), "add_context_rule" | "remove_context_rule") {
                return device_rule(&function, call.args.as_slice(), rules)
                    .map(|()| Needs::IsPasskeyAccount(contract));
            }
            if SITE_FUNCTIONS.contains(&function.as_str()) {
                Ok(Needs::IsSite(contract))
            } else {
                Err(format!("the function {function} is not paid for"))
            }
        }
        HostFunction::CreateContractV2(create) => {
            let right_code = matches!(&create.executable,
                ContractExecutable::Wasm(hash) if hex::encode(hash.0) == rules.account_wasm);
            if !right_code || !matches!(create.contract_id_preimage, ContractIdPreimage::Address(_)) {
                return Err("only passkey accounts are created".into());
            }
            let args: Vec<_> = create
                .constructor_args
                .iter()
                .map(scval::plain)
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?;
            let one_passkey = matches!(args.as_slice(), [signers, policies]
                if signers.as_array().is_some_and(|s| s.len() == 1
                    && s[0][0] == "External"
                    && s[0][1] == rules.webauthn_verifier.as_str()
                    && s[0].as_array().is_some_and(|parts| parts.len() == 3))
                && policies.as_object().is_some_and(serde_json::Map::is_empty));
            if one_passkey {
                Ok(Needs::Nothing)
            } else {
                Err("a new account must have exactly one passkey and no policy".into())
            }
        }
        _ => Err("this kind of operation is not paid for".into()),
    }
}
