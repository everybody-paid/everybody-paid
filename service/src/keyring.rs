//! Randomness, ids, hashes, and the key files. A key file is created with owner-only rights; one that
//! others can read is refused.

use std::{fs, io::Write, path::Path};

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|e| anyhow!("no randomness: {e}"))?;
    Ok(out)
}

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn unb64(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok()
}

/// A prefix and 22 random characters.
pub fn id(prefix: &str) -> Result<String> {
    Ok(format!("{prefix}{}", b64(&random::<16>()?)))
}

/// A secret handed to one person, stored only as its hash.
pub fn token() -> Result<String> {
    Ok(b64(&random::<32>()?))
}

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn mac(key: &[u8], data: &[u8]) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(data);
    mac
}

pub fn sign(key: &[u8], data: &[u8]) -> Vec<u8> {
    mac(key, data).finalize().into_bytes().to_vec()
}

/// Constant-time comparison.
pub fn signed(key: &[u8], data: &[u8], signature: &[u8]) -> bool {
    mac(key, data).verify_slice(signature).is_ok()
}

/// Reads 32 bytes (as 64 hex digits) from `path`, creating the file if there is none.
pub fn key_file(path: &Path) -> Result<[u8; 32]> {
    if !path.exists() {
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(folder)?;
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(path).with_context(|| format!("cannot create {}", path.display()))?;
        file.write_all(hex::encode(random::<32>()?).as_bytes())?;
        file.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            bail!("{} can be read by others (mode {:o}); make it 600", path.display(), mode & 0o777);
        }
    }
    let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let raw = hex::decode(text.trim()).ok().and_then(|b| <[u8; 32]>::try_from(b).ok());
    raw.with_context(|| format!("{} does not hold 64 hex digits", path.display()))
}

/// Encrypts a file's bytes, bound to its id so that two stored files cannot be swapped unnoticed.
pub fn seal(key: &[u8; 32], id: &str, plain: &[u8]) -> Result<([u8; 24], Vec<u8>)> {
    let nonce = random::<24>()?;
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: id.as_bytes() })
        .map_err(|_| anyhow!("could not encrypt"))?;
    Ok((nonce, sealed))
}

pub fn open(key: &[u8; 32], id: &str, nonce: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if nonce.len() != 24 {
        bail!("wrong nonce");
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: sealed, aad: id.as_bytes() })
        .map_err(|_| anyhow!("the stored file does not decrypt: wrong key or damaged"))
}
