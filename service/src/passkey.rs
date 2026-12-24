//! The check of a passkey sign-in (WebAuthn assertion), without attestation: the public key is the one
//! this person registered.

use anyhow::{bail, ensure, Context, Result};
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::keyring::unb64;

pub struct Assertion {
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub signature: Vec<u8>,
}

/// `public_key` is the 65 byte uncompressed point. Checks type, challenge, origin, the hash of the
/// relying party, presence and verification of the user, and the signature.
pub fn verify(
    assertion: &Assertion,
    public_key: &[u8],
    challenge: &[u8],
    origin: &str,
    rp_id: &str,
) -> Result<()> {
    let client: Value = serde_json::from_slice(&assertion.client_data).context("client data")?;
    ensure!(client["type"] == "webauthn.get", "not a sign-in");
    let answered = client["challenge"].as_str().and_then(unb64).context("no challenge")?;
    ensure!(answered == challenge, "another challenge");
    ensure!(client["origin"] == origin, "another origin");
    let data = &assertion.authenticator_data;
    if data.len() < 37 {
        bail!("authenticator data too short");
    }
    ensure!(data[..32] == Sha256::digest(rp_id.as_bytes())[..], "another site");
    // Bit 0: somebody was there. Bit 2: and proved who he is.
    ensure!(data[32] & 0x05 == 0x05, "the user was not verified");
    let key = VerifyingKey::from_sec1_bytes(public_key).context("bad public key")?;
    let signature = Signature::from_der(&assertion.signature).context("bad signature")?;
    let mut message = data.clone();
    message.extend_from_slice(&Sha256::digest(&assertion.client_data));
    key.verify(&message, &signature).context("the signature does not fit")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{signature::Signer, SigningKey};

    use super::*;
    use crate::keyring::b64;

    fn make(flags: u8, origin: &str, challenge: &[u8]) -> (Assertion, Vec<u8>) {
        let key = SigningKey::from_bytes(&[7u8; 32].into()).unwrap();
        let client_data = serde_json::to_vec(&serde_json::json!(
            {"type": "webauthn.get", "challenge": b64(challenge), "origin": origin}
        ))
        .unwrap();
        let mut data = Sha256::digest(b"localhost").to_vec();
        data.push(flags);
        data.extend([0; 4]);
        let mut message = data.clone();
        message.extend_from_slice(&Sha256::digest(&client_data));
        let signature: Signature = key.sign(&message);
        let public = key.verifying_key().to_encoded_point(false).as_bytes().to_vec();
        let signature = signature.to_der().as_bytes().to_vec();
        (Assertion { client_data, authenticator_data: data, signature }, public)
    }

    #[test]
    fn only_the_right_challenge_origin_site_user_and_signature_pass() {
        let origin = "http://localhost:8787";
        let ok = |a: &Assertion, k: &[u8]| verify(a, k, b"c1", origin, "localhost").is_ok();
        let (good, key) = make(0x05, origin, b"c1");
        assert!(ok(&good, &key));
        assert!(!ok(&make(0x01, origin, b"c1").0, &key), "present but not verified");
        assert!(!ok(&make(0x05, "http://evil.example", b"c1").0, &key));
        assert!(!ok(&make(0x05, origin, b"c2").0, &key), "an old challenge");
        assert!(verify(&good, &key, b"c1", origin, "other.example").is_err());
        let mut forged = make(0x05, origin, b"c1").0;
        forged.authenticator_data[36] ^= 1;
        assert!(!ok(&forged, &key));
    }
}
