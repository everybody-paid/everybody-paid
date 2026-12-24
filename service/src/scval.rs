//! Values of the contract: building them for calls and reading them into plain JSON.
//! In JSON, `u64` and `i128` are text (as the interface promises), structs are objects.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Map, Value};
use stellar_xdr::{
    AccountId, BytesM, ContractId, Int128Parts, Limits, PublicKey, ReadXdr, ScAddress, ScBytes, ScMap,
    ScMapEntry, ScString, ScSymbol, ScVal, ScVec, StringM, VecM, WriteXdr,
};

pub fn address(text: &str) -> Result<ScAddress> {
    match text.chars().next() {
        Some('G') => Ok(ScAddress::Account(text.parse::<AccountId>().map_err(|e| anyhow!("{text}: {e}"))?)),
        Some('C') => Ok(ScAddress::Contract(text.parse::<ContractId>().map_err(|e| anyhow!("{text}: {e}"))?)),
        _ => bail!("not an address: {text}"),
    }
}

pub fn account_id(text: &str) -> Result<AccountId> {
    match address(text)? {
        ScAddress::Account(id) => Ok(id),
        _ => bail!("not an account: {text}"),
    }
}

pub fn public_key(id: &AccountId) -> [u8; 32] {
    let PublicKey::PublicKeyTypeEd25519(key) = &id.0;
    key.0
}

pub fn addr(text: &str) -> Result<ScVal> {
    Ok(ScVal::Address(address(text)?))
}

pub fn u32v(n: u32) -> ScVal {
    ScVal::U32(n)
}

pub fn u64v(n: u64) -> ScVal {
    ScVal::U64(n)
}

pub fn i128v(n: i128) -> ScVal {
    ScVal::I128(Int128Parts { hi: (n >> 64) as i64, lo: n as u64 })
}

pub fn bytes(raw: &[u8]) -> Result<ScVal> {
    Ok(ScVal::Bytes(ScBytes(BytesM::try_from(raw.to_vec())?)))
}

/// A 32 byte hash from its 64 hex digits.
pub fn hash(hex_text: &str) -> Result<ScVal> {
    let raw = hex::decode(hex_text).context("not hex")?;
    if raw.len() != 32 {
        bail!("a hash has 32 bytes");
    }
    bytes(&raw)
}

pub fn string(text: &str) -> Result<ScVal> {
    Ok(ScVal::String(ScString(StringM::try_from(text.as_bytes().to_vec())?)))
}

pub fn symbol(text: &str) -> Result<ScVal> {
    Ok(ScVal::Symbol(ScSymbol(text.try_into()?)))
}

pub fn vec(items: Vec<ScVal>) -> Result<ScVal> {
    Ok(ScVal::Vec(Some(ScVec(VecM::try_from(items)?))))
}

/// A struct of the contract: a map with symbol keys in sorted order.
pub fn record(mut fields: Vec<(&str, ScVal)>) -> Result<ScVal> {
    fields.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let entries = fields
        .into_iter()
        .map(|(key, val)| Ok(ScMapEntry { key: symbol(key)?, val }))
        .collect::<Result<Vec<_>>>()?;
    Ok(ScVal::Map(Some(ScMap(VecM::try_from(entries)?))))
}

pub fn to_bytes(value: &ScVal) -> Result<Vec<u8>> {
    Ok(value.to_xdr(Limits::none())?)
}

pub fn from_base64(text: &str) -> Result<ScVal> {
    Ok(ScVal::from_xdr_base64(text, Limits::none())?)
}

pub fn plain(value: &ScVal) -> Result<Value> {
    Ok(match value {
        ScVal::Void => Value::Null,
        ScVal::Bool(b) => json!(b),
        ScVal::U32(n) => json!(n),
        ScVal::I32(n) => json!(n),
        ScVal::U64(n) => json!(n.to_string()),
        ScVal::I128(p) => json!(((i128::from(p.hi) << 64) | i128::from(p.lo)).to_string()),
        ScVal::Address(a) => json!(a.to_string()),
        ScVal::Bytes(b) => json!(hex::encode(b.0.as_slice())),
        ScVal::String(s) => json!(String::from_utf8_lossy(s.0.as_slice())),
        ScVal::Symbol(s) => json!(String::from_utf8_lossy(s.0.as_slice())),
        ScVal::Vec(Some(items)) => Value::Array(items.0.iter().map(plain).collect::<Result<_>>()?),
        ScVal::Map(Some(map)) => {
            let mut object = Map::new();
            for entry in map.0.iter() {
                let key = plain(&entry.key)?;
                object.insert(key.as_str().context("key is not text")?.to_string(), plain(&entry.val)?);
            }
            Value::Object(object)
        }
        other => bail!("unexpected value {other:?}"),
    })
}
