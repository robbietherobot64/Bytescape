//! AT Protocol signed commit objects.
//!
//! A commit object:
//! ```json
//! { "did": "did:web:...", "version": 3, "rev": "tid", "prev": <CID?>, "data": <CID> }
//! ```
//!
//! A signed commit wraps the commit as:
//! ```json
//! { "sig": <64-byte secp256k1 signature>, "payload": <dag-cbor-encoded commit> }
//! ```

use crate::error::{AppError, AppResult};
use crate::pds::cbor;
use crate::pds::cid::Cid;
use secp256k1::{Message, Secp256k1, SecretKey};

// ---------------------------------------------------------------------------
// Commit type
// ---------------------------------------------------------------------------

/// An unsigned AT Protocol commit.
#[derive(Debug, Clone)]
pub struct Commit {
    pub did: String,
    pub version: u64,
    pub rev: String,
    pub prev: Option<Cid>,
    pub data: Cid,
}

/// A signed commit (payload + signature).
#[derive(Debug, Clone)]
pub struct SignedCommit {
    pub sig: Vec<u8>,
    pub payload: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// Encode an unsigned commit to DAG-CBOR bytes.
///
/// Keys sorted by CBOR-encoded bytes (text strings: major type 3 + length + UTF-8):
/// "did"(0x63..) < "rev"(0x63..) < "data"(0x64..) < "prev"(0x64..) < "version"(0x67..)
pub fn encode_commit(commit: &Commit) -> Vec<u8> {
    let mut pairs = vec![
        (cbor::text("did"), cbor::text(&commit.did)),
        (cbor::text("rev"), cbor::text(&commit.rev)),
        (cbor::text("data"), cbor::cid_item(&commit.data)),
    ];
    if let Some(ref prev) = commit.prev {
        pairs.push((cbor::text("prev"), cbor::cid_item(prev)));
    }
    pairs.push((cbor::text("version"), cbor::uint(commit.version)));

    let item = cbor::sorted_map(pairs);
    cbor::encode(&item)
}

/// Encode a signed commit to DAG-CBOR bytes.
///
/// Keys sorted: "sig"(0x63..) < "payload"(0x67..)
pub fn encode_signed_commit(signed: &SignedCommit) -> Vec<u8> {
    let item = cbor::sorted_map(vec![
        (cbor::text("sig"), cbor::bytes(signed.sig.clone())),
        (cbor::text("payload"), cbor::bytes(signed.payload.clone())),
    ]);
    cbor::encode(&item)
}

/// Decode an unsigned commit from DAG-CBOR bytes.
pub fn decode_commit(data: &[u8]) -> AppResult<Commit> {
    let item = cbor::decode(data)?;

    let did = item.get("did")?.as_text()?.to_string();
    let version = item.get("version")?.as_u64()?;
    let rev = item.get("rev")?.as_text()?.to_string();
    let data_cid = item.get("data")?.as_cid()?;
    let prev = match item.get_opt("prev")? {
        Some(p) if !p.is_null() => Some(p.as_cid()?),
        _ => None,
    };

    Ok(Commit {
        did,
        version,
        rev,
        prev,
        data: data_cid,
    })
}

/// Decode a signed commit from DAG-CBOR bytes.
pub fn decode_signed_commit(data: &[u8]) -> AppResult<SignedCommit> {
    let item = cbor::decode(data)?;

    let sig = item.get("sig")?.as_bytes()?.to_vec();
    let payload = item.get("payload")?.as_bytes()?.to_vec();

    Ok(SignedCommit { sig, payload })
}

// ---------------------------------------------------------------------------
// Signing
// ---------------------------------------------------------------------------

/// Sign a commit with a secp256k1 private key.
///
/// The signature is 64 bytes (r || s, compact format).
pub fn sign_commit(commit: &Commit, private_key_bytes: &[u8]) -> AppResult<SignedCommit> {
    let secp = Secp256k1::new();
    let secret_key = SecretKey::from_slice(private_key_bytes)
        .map_err(|e| AppError::Internal(format!("invalid private key: {e}")))?;

    let payload = encode_commit(commit);
    let hash = crate::pds::cid::sha256_for_signing(&payload);
    let message = Message::from_digest(hash);

    let signature = secp.sign_ecdsa(&message, &secret_key);
    let sig_bytes = signature.serialize_compact().to_vec();

    Ok(SignedCommit {
        sig: sig_bytes,
        payload,
    })
}

/// Verify a signed commit and return the unsigned commit.
///
/// Note: this requires the public key, which we don't have here.
/// For verification, use `verify_signed_commit_with_key`.
pub fn decode_and_verify_signed_commit(
    signed: &SignedCommit,
    public_key_bytes: &[u8],
) -> AppResult<Commit> {
    use secp256k1::{ecdsa::Signature, PublicKey};

    let secp = Secp256k1::new();
    let public_key = PublicKey::from_slice(public_key_bytes)
        .map_err(|e| AppError::Internal(format!("invalid public key: {e}")))?;

    let hash = crate::pds::cid::sha256_for_signing(&signed.payload);
    let message = Message::from_digest(hash);
    let signature = Signature::from_compact(&signed.sig)
        .map_err(|e| AppError::Internal(format!("invalid signature: {e}")))?;

    secp.verify_ecdsa(&message, &signature, &public_key)
        .map_err(|_| AppError::Internal("signature verification failed".into()))?;

    decode_commit(&signed.payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pds::account::generate_signing_keypair;

    #[test]
    fn test_commit_encode_decode() {
        let commit = Commit {
            did: "did:web:alice.bytescape.social".to_string(),
            version: 3,
            rev: "3jui7kd2viz2c".to_string(),
            prev: None,
            data: Cid::new_dag_cbor_sha256(b"mst root"),
        };

        let encoded = encode_commit(&commit);
        let decoded = decode_commit(&encoded).unwrap();

        assert_eq!(decoded.did, commit.did);
        assert_eq!(decoded.version, 3);
        assert_eq!(decoded.rev, commit.rev);
        assert!(decoded.prev.is_none());
        assert_eq!(decoded.data, commit.data);
    }

    #[test]
    fn test_commit_with_prev() {
        let prev_cid = Cid::new_dag_cbor_sha256(b"previous commit");
        let commit = Commit {
            did: "did:web:alice.bytescape.social".to_string(),
            version: 3,
            rev: "3jui7kd2viz2c".to_string(),
            prev: Some(prev_cid.clone()),
            data: Cid::new_dag_cbor_sha256(b"mst root"),
        };

        let encoded = encode_commit(&commit);
        let decoded = decode_commit(&encoded).unwrap();

        assert_eq!(decoded.prev, Some(prev_cid));
    }

    #[test]
    fn test_sign_and_verify() {
        let (private_key, public_multikey) = generate_signing_keypair();

        // Decode public key from multikey
        let (_, decoded) = multibase::decode(&public_multikey).unwrap();
        // Skip multicodec prefix byte (0xe7)
        let public_key_bytes = &decoded[1..];

        let commit = Commit {
            did: "did:web:test.bytescape.social".to_string(),
            version: 3,
            rev: "3jui7kd2viz2c".to_string(),
            prev: None,
            data: Cid::new_dag_cbor_sha256(b"mst root"),
        };

        let signed = sign_commit(&commit, &private_key).unwrap();
        assert_eq!(signed.sig.len(), 64);

        let verified = decode_and_verify_signed_commit(&signed, public_key_bytes).unwrap();
        assert_eq!(verified.did, commit.did);
        assert_eq!(verified.rev, commit.rev);
        assert_eq!(verified.data, commit.data);
    }

    #[test]
    fn test_signed_commit_encode_decode() {
        let signed = SignedCommit {
            sig: vec![0u8; 64],
            payload: vec![1, 2, 3, 4],
        };

        let encoded = encode_signed_commit(&signed);
        let decoded = decode_signed_commit(&encoded).unwrap();
        assert_eq!(decoded.sig, signed.sig);
        assert_eq!(decoded.payload, signed.payload);
    }
}
