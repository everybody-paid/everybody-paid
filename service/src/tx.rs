//! Building, signing and sending transactions. Keys live in memory only.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use ed25519_dalek::{Signer as _, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use stellar_xdr::{
    AccountId, DecoratedSignature, Hash, HashIdPreimage, HashIdPreimageSorobanAuthorization,
    HashIdPreimageSorobanAuthorizationWithAddress, HostFunction, InvokeHostFunctionOp, LedgerKey,
    LedgerKeyAccount, Limits, Memo, MuxedAccount, Operation, OperationBody, Preconditions, PublicKey,
    ReadXdr, SequenceNumber, Signature, SignatureHint, SorobanAuthorizationEntry, SorobanCredentials,
    SorobanTransactionData, Transaction, TransactionEnvelope, TransactionExt, TransactionSignaturePayload,
    TransactionSignaturePayloadTaggedTransaction, TransactionV1Envelope, Uint256, VecM, WriteXdr,
};

use crate::{config::PASSPHRASE, rpc::Rpc, scval};

#[derive(Clone)]
pub struct Key {
    secret: SigningKey,
    pub address: String,
}

impl Key {
    pub fn random() -> Result<Self> {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| anyhow!("no randomness: {e}"))?;
        Ok(Self::from_seed(seed))
    }

    pub fn from_seed(seed: [u8; 32]) -> Self {
        let secret = SigningKey::from_bytes(&seed);
        let public = PublicKey::PublicKeyTypeEd25519(Uint256(secret.verifying_key().to_bytes()));
        let address = AccountId(public).to_string();
        Key { secret, address }
    }

    /// A key that follows from this one and a label, so that it needs no file of its own.
    pub fn derived(&self, label: &str) -> Self {
        let mut seed = Sha256::new();
        seed.update(self.secret.to_bytes());
        seed.update(label.as_bytes());
        Self::from_seed(seed.finalize().into())
    }

    fn public(&self) -> [u8; 32] {
        self.secret.verifying_key().to_bytes()
    }

    fn muxed(&self) -> MuxedAccount {
        MuxedAccount::Ed25519(Uint256(self.public()))
    }
}

pub fn network_id() -> Hash {
    Hash(Sha256::digest(PASSPHRASE.as_bytes()).into())
}

pub async fn next_sequence(rpc: &Rpc, address: &str) -> Result<i64> {
    let key = LedgerKey::Account(LedgerKeyAccount { account_id: scval::account_id(address)? });
    match rpc.ledger_entry(&key).await?.context("account does not exist")? {
        stellar_xdr::LedgerEntryData::Account(account) => Ok(account.seq_num.0 + 1),
        _ => bail!("not an account"),
    }
}

pub fn invoke_op(function: HostFunction, auth: Vec<SorobanAuthorizationEntry>) -> Result<Operation> {
    let body = InvokeHostFunctionOp { host_function: function, auth: VecM::try_from(auth)? };
    Ok(Operation { source_account: None, body: OperationBody::InvokeHostFunction(body) })
}

pub fn build(source: &Key, sequence: i64, fee: u32, ops: Vec<Operation>) -> Result<Transaction> {
    Ok(Transaction {
        source_account: source.muxed(),
        fee,
        seq_num: SequenceNumber(sequence),
        cond: Preconditions::None,
        memo: Memo::None,
        operations: VecM::try_from(ops)?,
        ext: TransactionExt::V0,
    })
}

/// The hash by which the network will know this transaction; what the signatures cover.
pub fn hash(tx: &Transaction) -> Result<[u8; 32]> {
    let payload = TransactionSignaturePayload {
        network_id: network_id(),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
    };
    Ok(Sha256::digest(payload.to_xdr(Limits::none())?).into())
}

pub fn envelope(tx: Transaction, signers: &[&Key]) -> Result<TransactionEnvelope> {
    let digest = hash(&tx)?;
    let signatures = signers
        .iter()
        .map(|key| {
            let hint: [u8; 4] = key.public()[28..].try_into()?;
            let signature = Signature(key.secret.sign(&digest).to_bytes().to_vec().try_into()?);
            Ok(DecoratedSignature { hint: SignatureHint(hint), signature })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(TransactionEnvelope::Tx(TransactionV1Envelope { tx, signatures: VecM::try_from(signatures)? }))
}

/// Signs an authorisation for a classic account, valid until `expires` (a ledger number).
pub fn sign_auth(entry: &mut SorobanAuthorizationEntry, key: &Key, expires: u32) -> Result<()> {
    let invocation = entry.root_invocation.clone();
    let (credentials, with_address) = match &mut entry.credentials {
        SorobanCredentials::Address(c) => (c, false),
        SorobanCredentials::AddressV2(c) => (c, true),
        _ => bail!("this authorisation cannot be signed with a key"),
    };
    let preimage = if with_address {
        HashIdPreimage::SorobanAuthorizationWithAddress(HashIdPreimageSorobanAuthorizationWithAddress {
            network_id: network_id(),
            nonce: credentials.nonce,
            signature_expiration_ledger: expires,
            address: credentials.address.clone(),
            invocation,
        })
    } else {
        HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
            network_id: network_id(),
            nonce: credentials.nonce,
            signature_expiration_ledger: expires,
            invocation,
        })
    };
    let digest = Sha256::digest(preimage.to_xdr(Limits::none())?);
    let signature = scval::record(vec![
        ("public_key", scval::bytes(&key.public())?),
        ("signature", scval::bytes(&key.secret.sign(&digest).to_bytes())?),
    ])?;
    credentials.signature_expiration_ledger = expires;
    credentials.signature = scval::vec(vec![signature])?;
    Ok(())
}

/// What the network says a contract call needs.
pub struct Simulation {
    pub data: Option<SorobanTransactionData>,
    pub auth: Vec<SorobanAuthorizationEntry>,
    pub min_resource_fee: i64,
    pub result: Option<stellar_xdr::ScVal>,
}

/// Why the network would refuse a call.
#[derive(Debug)]
pub struct Refused {
    pub message: String,
    /// The number from the contract's `error.rs`, if the contract said no.
    pub contract_error: Option<u32>,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.contract_error {
            Some(n) => write!(f, "refused: {}", crate::text::contract_error(n)),
            None => write!(f, "refused by the network: {}", self.message),
        }
    }
}

impl std::error::Error for Refused {}

pub fn refusal(message: &str) -> Refused {
    let contract_error = message
        .split_once("Error(Contract, #")
        .and_then(|(_, rest)| rest.split_once(')'))
        .and_then(|(n, _)| n.parse().ok());
    let mut short = message.to_string();
    short.truncate(message.char_indices().nth(400).map_or(message.len(), |(i, _)| i));
    Refused { message: short, contract_error }
}

/// `enforce` checks the signatures that are already there; otherwise the network records what is needed.
pub async fn simulate(rpc: &Rpc, tx: &Transaction, enforce: bool) -> Result<Simulation> {
    let envelope = envelope(tx.clone(), &[])?.to_xdr_base64(Limits::none())?;
    let mut params = json!({"transaction": envelope});
    if enforce {
        params["authMode"] = json!("enforce");
    }
    let answer = rpc.call("simulateTransaction", params).await?;
    if let Some(error) = answer["error"].as_str() {
        return Err(refusal(error).into());
    }
    let data = match answer["transactionData"].as_str() {
        Some(xdr) if !xdr.is_empty() => Some(SorobanTransactionData::from_xdr_base64(xdr, Limits::none())?),
        _ => None,
    };
    let first = &answer["results"][0];
    let auth = first["auth"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|xdr| Ok(SorobanAuthorizationEntry::from_xdr_base64(xdr, Limits::none())?))
        .collect::<Result<Vec<_>>>()?;
    let result = first["xdr"].as_str().map(scval::from_base64).transpose()?;
    let min_resource_fee = answer["minResourceFee"].as_str().and_then(|f| f.parse().ok()).unwrap_or(0);
    Ok(Simulation { data, auth, min_resource_fee, result })
}

/// Adds the resources of the simulation with a tenth of headroom, because the ledger moves on between
/// the two. Returns the highest fee the transaction can cost, in stroops.
pub fn assemble(tx: &mut Transaction, simulation: &Simulation) -> Result<i64> {
    let mut data = simulation.data.clone().context("the simulation gave no resources")?;
    data.resource_fee = data.resource_fee.max(simulation.min_resource_fee) * 11 / 10;
    data.resources.instructions = data.resources.instructions / 10 * 11;
    let fee = data.resource_fee + 10_000;
    tx.fee = u32::try_from(fee).context("fee too high")?;
    tx.ext = TransactionExt::V1(data);
    Ok(fee)
}

#[derive(Clone, Debug)]
pub struct Sent {
    pub hash: String,
    pub success: bool,
    /// Close time of the latest ledger when the result was read: the network's clock.
    pub ledger_time: u64,
}

/// Sends and waits for the ledger.
pub async fn send(rpc: &Rpc, envelope: &TransactionEnvelope) -> Result<Sent> {
    let xdr = envelope.to_xdr_base64(Limits::none())?;
    let mut answer = rpc.call("sendTransaction", json!({"transaction": xdr})).await?;
    for _ in 0..5 {
        if answer["status"].as_str() != Some("TRY_AGAIN_LATER") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        answer = rpc.call("sendTransaction", json!({"transaction": xdr})).await?;
    }
    let hash = answer["hash"].as_str().context("no transaction hash")?.to_string();
    if !matches!(answer["status"].as_str(), Some("PENDING" | "DUPLICATE")) {
        bail!("the network did not take the transaction {hash}: {answer}");
    }
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(1000)).await;
        let result = rpc.call("getTransaction", json!({"hash": hash})).await?;
        let status = result["status"].as_str().unwrap_or("NOT_FOUND");
        if status != "NOT_FOUND" {
            let ledger_time =
                result["latestLedgerCloseTime"].as_str().and_then(|t| t.parse().ok()).unwrap_or(0);
            return Ok(Sent { hash, success: status == "SUCCESS", ledger_time });
        }
    }
    bail!("no answer for transaction {hash} within 40 seconds")
}

/// A transaction of classic operations, signed and paid by one key.
pub async fn classic(rpc: &Rpc, source: &Key, ops: Vec<Operation>) -> Result<Sent> {
    let fee = 10_000 * u32::try_from(ops.len())?;
    let tx = build(source, next_sequence(rpc, &source.address).await?, fee, ops)?;
    let sent = send(rpc, &envelope(tx, &[source])?).await?;
    if !sent.success {
        bail!("transaction {} failed", sent.hash);
    }
    Ok(sent)
}
