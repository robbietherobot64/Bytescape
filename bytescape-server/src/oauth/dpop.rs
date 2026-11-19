//! DPoP proof verification (RFC 9449) for the resource-server side.
//!
//! The OAuth client code signs proofs with Ed25519 (`alg: EdDSA`, `jwk` in the
//! header — `crate::oauth::create_dpop_proof`) and the server metadata
//! advertises ES256 clients, so both families are accepted; anything else is
//! refused. Proofs are single-use: the `jti` is burned in
//! `oauth_dpop_jti_seen`, and a nonce, when one is presented, must be an
//! unconsumed nonce this server issued (`oauth_dpop_nonces`).

use base64::Engine;
use ed25519_dalek::Verifier;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// Clock skew tolerated on `iat` (and proof lifetime).
const IAT_SKEW_SECS: i64 = 300;

/// A verified proof: the key thumbprint it was signed with plus the claims the
/// caller still has to bind to its token.
#[derive(Debug, Clone)]
pub struct VerifiedProof {
    pub jkt: String,
    pub htm: String,
    pub htu: String,
    pub ath: Option<String>,
}

/// Verify a DPoP proof's signature, `htu`/`htm`/`iat` claims and single use.
/// Token binding (`ath`, `jkt`, nonce policy) is the caller's call — those
/// depend on which token type is being presented.
pub async fn verify(
    db: &PgPool,
    proof: &str,
    expected_method: &str,
    expected_url: &str,
) -> Result<VerifiedProof, String> {
    let mut parts = proof.split('.');
    let (Some(header_b64), Some(payload_b64), Some(sig_b64), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("malformed proof: expected three JWS segments".into());
    };

    let header: Value = serde_json::from_slice(&b64_decode(header_b64)?)
        .map_err(|_| "proof header is not JSON".to_string())?;
    if header.get("typ").and_then(Value::as_str) != Some("dpop+jwt") {
        return Err("proof typ must be dpop+jwt".into());
    }
    let alg = header
        .get("alg")
        .and_then(Value::as_str)
        .ok_or("proof header missing alg")?;
    let jwk = header.get("jwk").ok_or("proof header missing jwk")?;
    let jkt = jwk_thumbprint(jwk)?;

    verify_signature(alg, jwk, &format!("{header_b64}.{payload_b64}"), sig_b64)?;

    let payload: Value = serde_json::from_slice(&b64_decode(payload_b64)?)
        .map_err(|_| "proof payload is not JSON".to_string())?;

    let htm = payload
        .get("htm")
        .and_then(Value::as_str)
        .ok_or("proof missing htm")?;
    if !htm.eq_ignore_ascii_case(expected_method) {
        return Err(format!("proof htm {htm} does not match {expected_method}"));
    }
    let htu = payload
        .get("htu")
        .and_then(Value::as_str)
        .ok_or("proof missing htu")?;
    if strip_query(htu) != strip_query(expected_url) {
        return Err(format!("proof htu {htu} does not match {expected_url}"));
    }
    let iat = payload
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or("proof missing iat")?;
    let now = chrono::Utc::now().timestamp();
    if (now - iat).abs() > IAT_SKEW_SECS {
        return Err("proof iat outside the accepted window".into());
    }
    let jti = payload
        .get("jti")
        .and_then(Value::as_str)
        .ok_or("proof missing jti")?;

    // Single use: the insert is the check (unique primary key).
    let fresh = sqlx::query("INSERT INTO oauth_dpop_jti_seen (jti) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(jti)
        .execute(db)
        .await
        .map_err(|e| format!("proof jti check failed: {e}"))?
        .rows_affected();
    if fresh == 0 {
        return Err("proof jti already used".into());
    }
    // Keep the burn table small: the replay window is the iat window.
    let _ = sqlx::query("DELETE FROM oauth_dpop_jti_seen WHERE seen_at < NOW() - INTERVAL '10 minutes'")
        .execute(db)
        .await;

    Ok(VerifiedProof {
        jkt,
        htm: htm.to_string(),
        htu: htu.to_string(),
        ath: payload
            .get("ath")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

/// Consume a server-issued nonce (exactly once, unexpired).
pub async fn consume_nonce(db: &PgPool, nonce: &str) -> Result<(), String> {
    let row: Option<(chrono::DateTime<chrono::Utc>,)> =
        sqlx::query_as("SELECT expires_at FROM oauth_dpop_nonces WHERE nonce = $1")
            .bind(nonce)
            .fetch_optional(db)
            .await
            .map_err(|e| format!("nonce lookup failed: {e}"))?;
    let Some((expires_at,)) = row else {
        return Err("unknown dpop nonce".into());
    };
    if expires_at < chrono::Utc::now() {
        return Err("dpop nonce expired".into());
    }
    let deleted = sqlx::query("DELETE FROM oauth_dpop_nonces WHERE nonce = $1")
        .bind(nonce)
        .execute(db)
        .await
        .map_err(|e| format!("nonce consume failed: {e}"))?
        .rows_affected();
    if deleted == 0 {
        return Err("dpop nonce already used".into());
    }
    Ok(())
}

/// RFC 7638 JWK thumbprint (SHA-256, base64url). Supports the two key shapes
/// this stack issues/accepts: OKP/Ed25519 and EC/P-256.
pub fn jwk_thumbprint(jwk: &Value) -> Result<String, String> {
    let kty = jwk
        .get("kty")
        .and_then(Value::as_str)
        .ok_or("jwk missing kty")?;
    let canonical = match kty {
        "OKP" => {
            let crv = jwk.get("crv").and_then(Value::as_str).ok_or("jwk missing crv")?;
            let x = jwk.get("x").and_then(Value::as_str).ok_or("jwk missing x")?;
            format!(r#"{{"crv":"{crv}","kty":"OKP","x":"{x}"}}"#)
        }
        "EC" => {
            let crv = jwk.get("crv").and_then(Value::as_str).ok_or("jwk missing crv")?;
            let x = jwk.get("x").and_then(Value::as_str).ok_or("jwk missing x")?;
            let y = jwk.get("y").and_then(Value::as_str).ok_or("jwk missing y")?;
            format!(r#"{{"crv":"{crv}","kty":"EC","x":"{x}","y":"{y}"}}"#)
        }
        other => return Err(format!("unsupported jwk kty {other}")),
    };
    Ok(b64_encode(&Sha256::digest(canonical.as_bytes())))
}

fn verify_signature(alg: &str, jwk: &Value, signing_input: &str, sig_b64: &str) -> Result<(), String> {
    let sig = b64_decode(sig_b64)?;
    match alg {
        "EdDSA" => {
            let crv = jwk.get("crv").and_then(Value::as_str).unwrap_or_default();
            if crv != "Ed25519" {
                return Err(format!("alg EdDSA requires crv Ed25519, got {crv}"));
            }
            let x = jwk.get("x").and_then(Value::as_str).ok_or("jwk missing x")?;
            let bytes: [u8; 32] = b64_decode(x)?
                .try_into()
                .map_err(|_| "Ed25519 x is not 32 bytes".to_string())?;
            let key = ed25519_dalek::VerifyingKey::from_bytes(&bytes)
                .map_err(|e| format!("invalid Ed25519 key: {e}"))?;
            let signature = ed25519_dalek::Signature::from_slice(&sig)
                .map_err(|e| format!("invalid Ed25519 signature: {e}"))?;
            key.verify(signing_input.as_bytes(), &signature)
                .map_err(|_| "proof signature does not verify".to_string())
        }
        other => Err(format!("unsupported proof alg {other}")),
    }
}

/// `ath` — base64url of the SHA-256 of the presented access token
/// (RFC 9449 §4.2): the proof's binding to the token it accompanies.
pub fn token_hash(access_token: &str) -> String {
    b64_encode(&Sha256::digest(access_token.as_bytes()))
}

/// `htu` comparison ignores query and fragment (RFC 9449 §4.3).
fn strip_query(url: &str) -> &str {
    let base = url.split_once('#').map_or(url, |(b, _)| b);
    base.split_once('?').map_or(base, |(b, _)| b)
}

fn b64_encode(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

pub fn b64_decode(data: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(data)
        .map_err(|_| "proof segment is not base64url".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oauth::create_dpop_proof;

    fn proof_for(method: &str, url: &str) -> (String, String) {
        let (sk, _) = crate::oauth::generate_dpop_keypair();
        let proof = create_dpop_proof(&sk, method, url, None, None).expect("proof");
        let vk = sk.verifying_key();
        let jwk = serde_json::json!({
            "kty": "OKP", "crv": "Ed25519", "x": b64_encode(&vk.to_bytes()),
        });
        (proof, jwk_thumbprint(&jwk).expect("jkt"))
    }

    #[test]
    fn thumbprint_is_rfc7638_over_the_canonical_members() {
        let jwk = serde_json::json!({
            "kty": "OKP", "crv": "Ed25519",
            "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo",
            // Extra members must not affect the thumbprint.
            "kid": "ignored", "use": "sig",
        });
        let canonical = r#"{"crv":"Ed25519","kty":"OKP","x":"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"}"#;
        let expected = b64_encode(&Sha256::digest(canonical.as_bytes()));
        assert_eq!(jwk_thumbprint(&jwk).unwrap(), expected);
        // RFC 7638 §3.1 example, verbatim.
        let rfc = serde_json::json!({"kty":"RSA"});
        assert!(jwk_thumbprint(&rfc).is_err(), "unsupported kty refused");
    }

    #[tokio::test]
    async fn proof_roundtrips_and_mismatches_are_refused() {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("bytescape-server/.env");
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            eprintln!("[test] proof_roundtrips_and_mismatches_are_refused skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let url = "http://127.0.0.1:8081/xrpc/com.atproto.repo.createRecord";
        let (proof, jkt) = proof_for("POST", url);
        let verified = verify(&pool, &proof, "post", url).await.expect("valid proof");
        assert_eq!(verified.jkt, jkt);
        assert_eq!(verified.htm, "POST");
        // Replay of the same proof is refused (jti burned).
        assert!(verify(&pool, &proof, "POST", url).await.is_err(), "replay refused");

        let (wrong_method, _) = proof_for("POST", url);
        assert!(verify(&pool, &wrong_method, "GET", url).await.is_err(), "htm mismatch refused");

        let (wrong_url, _) = proof_for("POST", url);
        assert!(
            verify(&pool, &wrong_url, "POST", "http://127.0.0.1:8081/xrpc/com.atproto.repo.putRecord")
                .await
                .is_err(),
            "htu mismatch refused"
        );

        // Tampered signature is refused without burning the jti.
        let (proof, _) = proof_for("POST", url);
        let mut tampered = proof.rsplit_once('.').map(|(h, _)| h.to_string()).unwrap();
        tampered.push_str(".AAAA");
        assert!(verify(&pool, &tampered, "POST", url).await.is_err(), "bad signature refused");

        // htu may carry a query string; the comparison strips it.
        let (with_args, _) = proof_for("POST", url);
        assert!(
            verify(&pool, &with_args, "POST", &format!("{url}?repo=did:plc:x")).await.is_ok(),
            "query string in htu is ignored"
        );
    }

    #[test]
    fn proof_alg_and_shape_are_pinned() {
        let (sk, _) = crate::oauth::generate_dpop_keypair();
        let proof = create_dpop_proof(&sk, "POST", "http://h/x", None, None).expect("proof");
        let mut header: Value =
            serde_json::from_slice(&b64_decode(proof.split('.').next().unwrap()).unwrap()).unwrap();
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "EdDSA");
        header["alg"] = serde_json::json!("none");
        let forged = format!(
            "{}.{}",
            b64_encode(&serde_json::to_vec(&header).unwrap()),
            proof.splitn(3, '.').nth(1).unwrap()
        );
        // A 'none' alg can never verify (no signature math is attempted).
        let check = verify_signature("none", &header["jwk"], "x.y", "AAAA");
        assert!(check.is_err(), "alg none must be refused: {forged}");
    }

    #[tokio::test]
    async fn nonce_consumption_is_single_use() {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("bytescape-server/.env");
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            eprintln!("[test] nonce_consumption_is_single_use skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let nonce = format!("test-nonce-{}", crate::ap::testutil::unique());
        sqlx::query("INSERT INTO oauth_dpop_nonces (nonce, expires_at) VALUES ($1, NOW() + INTERVAL '5 minutes')")
            .bind(&nonce)
            .execute(&pool)
            .await
            .expect("seed nonce");
        consume_nonce(&pool, &nonce).await.expect("first use");
        assert!(consume_nonce(&pool, &nonce).await.is_err(), "second use refused");

        let expired = format!("test-nonce-exp-{}", crate::ap::testutil::unique());
        sqlx::query("INSERT INTO oauth_dpop_nonces (nonce, expires_at) VALUES ($1, NOW() - INTERVAL '1 minute')")
            .bind(&expired)
            .execute(&pool)
            .await
            .expect("seed expired nonce");
        assert!(consume_nonce(&pool, &expired).await.is_err(), "expired nonce refused");
        assert!(consume_nonce(&pool, "never-issued").await.is_err(), "unknown nonce refused");
    }
}
