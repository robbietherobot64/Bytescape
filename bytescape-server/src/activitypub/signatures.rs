//! HTTP Signatures for ActivityPub federation (draft-cavage-http-signatures-12).
//!
//! Every outbound request is signed with the actor's Ed25519 key, and every
//! inbound request's signature is verified against the sender's public key.
//!
//! Uses `ed25519-dalek` for all crypto operations (no Iroh dependency).

use sha2::{Sha256, Digest};
use base64::Engine;
use super::ed25519;
use crate::db::actors::ActorRow;

/// Sign an outgoing POST request body with the actor's Ed25519 key.
pub fn sign_post_request(
    target_url: &str,
    body: &[u8],
    key_id: &str,
    secret_key_hex: &str,
) -> Result<(String, String), String> {
    let parsed = url::Url::parse(target_url)
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed.host_str().unwrap_or("bytescape.social");
    let path = parsed.path();

    let body_digest = Sha256::digest(body);
    let digest_b64 = base64::engine::general_purpose::STANDARD.encode(body_digest);
    let digest_header = format!("SHA-256={}", digest_b64);

    let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();

    let signing_string = format!(
        "(request-target): post {}\nhost: {}\ndate: {}\ndigest: {}",
        path, host, date, digest_header
    );

    let sk = ed25519::secret_from_hex(secret_key_hex)?;
    let signature = ed25519::sign(&sk, signing_string.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());

    let signature_header = format!(
        r#"keyId="{}",algorithm="ed25519",headers="(request-target) host date",signature="{}""#,
        key_id, sig_b64
    );

    Ok((signature_header, date))
}

/// Send a signed HTTP POST request to a remote inbox using the actor's key.
/// Combines sign_post_request with reqwest to create and send the request.
pub async fn signed_post(
    http: &reqwest::Client,
    inbox_url: &str,
    body: &str,
    actor: &ActorRow,
) -> Result<reqwest::Response, Box<dyn std::error::Error + Send + Sync>> {
    let domain = &actor.domain;
    let key_id = format!("https://{}/@{}#main-key", domain, actor.username);

    let (signature, date) = sign_post_request(inbox_url, body.as_bytes(), &key_id, &actor.public_key)?;

    let resp = http
        .post(inbox_url)
        .header("Content-Type", "application/activity+json")
        .header("Signature", &signature)
        .header("Date", &date)
        .header("Digest", format!("SHA-256={}", {
            let digest = Sha256::digest(body.as_bytes());
            base64::engine::general_purpose::STANDARD.encode(digest)
        }))
        .body(body.to_string())
        .send()
        .await?;

    Ok(resp)
}

/// Sign an outgoing GET request.
pub fn sign_get_request(
    target_url: &str,
    key_id: &str,
    secret_key_hex: &str,
) -> Result<(String, String), String> {
    let parsed = url::Url::parse(target_url)
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed.host_str().unwrap_or("bytescape.social");
    let path = parsed.path();

    let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();

    let signing_string = format!(
        "(request-target): get {}\nhost: {}\ndate: {}",
        path, host, date
    );

    let sk = ed25519::secret_from_hex(secret_key_hex)?;
    let signature = ed25519::sign(&sk, signing_string.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());

    let signature_header = format!(
        r#"keyId="{}",algorithm="ed25519",headers="(request-target) host date",signature="{}""#,
        key_id, sig_b64
    );

    Ok((signature_header, date))
}

/// Verify an incoming HTTP Signature against a remote actor's public key PEM.
pub fn verify_ed25519_signature(
    signature_b64: &str,
    signing_string: &str,
    public_key_pem: &str,
) -> bool {
    let sig_bytes = match base64::engine::general_purpose::STANDARD
        .decode(signature_b64)
    {
        Ok(b) if b.len() == 64 => {
            let mut arr = [0u8; 64];
            arr.copy_from_slice(&b);
            arr
        }
        _ => return false,
    };

    let pk_bytes = match pem_to_pubkey_bytes(public_key_pem) {
        Some(b) => b,
        None => return false,
    };

    let pk = match ed25519::public_from_bytes(&pk_bytes) {
        Ok(p) => p,
        Err(_) => return false,
    };

    let sig = ed25519::signature_from_bytes(&sig_bytes);
    ed25519::verify(&pk, signing_string.as_bytes(), &sig).is_ok()
}

/// Extract components from an HTTP Signature header.
pub fn parse_signature_header(header: &str) -> Option<SignatureParams> {
    let mut key_id = None;
    let mut signature = None;
    let mut headers = None;

    for part in header.split(',') {
        let part = part.trim();
        if let Some(val) = part.strip_prefix(r#"keyId=""#) {
            key_id = val.strip_suffix('"').map(|s| s.to_string());
        } else if let Some(val) = part.strip_prefix(r#"signature=""#) {
            signature = val.strip_suffix('"').map(|s| s.to_string());
        } else if let Some(val) = part.strip_prefix(r#"headers=""#) {
            headers = val.strip_suffix('"').map(|s| s.to_string());
        }
    }

    Some(SignatureParams {
        key_id: key_id?,
        signature: signature?,
        headers: headers.unwrap_or_else(|| "(request-target) host date".to_string()),
    })
}

/// Components extracted from an HTTP Signature header.
pub struct SignatureParams {
    pub key_id: String,
    pub signature: String,
    pub headers: String,
}

/// Rebuild the signing string from request attributes for verification.
pub fn rebuild_signing_string(
    method: &str,
    path: &str,
    host: &str,
    date: &str,
    digest: Option<&str>,
    headers: &str,
) -> String {
    let mut parts = Vec::new();
    for h in headers.split(' ') {
        let h = h.trim();
        match h {
            "(request-target)" => {
                parts.push(format!("(request-target): {} {}", method.to_lowercase(), path));
            }
            "host" => parts.push(format!("host: {}", host)),
            "date" => parts.push(format!("date: {}", date)),
            "digest" => {
                if let Some(d) = digest {
                    parts.push(format!("digest: {}", d));
                }
            }
            _ => {}
        }
    }
    parts.join("\n")
}

/// Extract the raw 32-byte Ed25519 public key from a PEM string.
fn pem_to_pubkey_bytes(pem: &str) -> Option<[u8; 32]> {
    let mut b64 = String::new();
    for line in pem.lines() {
        if line.starts_with("-----") { continue; }
        b64.push_str(line.trim());
    }
    let der = base64::engine::general_purpose::STANDARD.decode(&b64).ok()?;
    // DER structure: SEQUENCE(42) → SEQUENCE(5) → OID(3) → BIT STRING(33) → key(32)
    if der.len() < 44 { return None; }
    let mut key = [0u8; 32];
    key.copy_from_slice(&der[12..44]);
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key_pair() -> (String, [u8; 32]) {
        let sk = ed25519::generate_secret();
        let pk = ed25519::secret_to_public(&sk);
        let sk_hex = ed25519::secret_to_hex(&sk);
        let pk_bytes = ed25519::public_to_bytes(&pk);
        (sk_hex, pk_bytes)
    }

    #[test]
    fn test_sign_and_verify_roundtrip() {
        let (sk_hex, pk_bytes) = test_key_pair();
        let pem = crate::activitypub::actor::ed25519_public_key_to_pem(&pk_bytes);
        let body = b"hello world";

        // POST sign has: digest, date headers
        let (_sig_header, _date) = sign_post_request(
            "https://mastodon.social/inbox",
            body,
            "https://bytescape.social/@alice#main-key",
            &sk_hex,
        ).unwrap();

        // GET verify has: just date header
        let (get_header, get_date) = sign_get_request(
            "https://mastodon.social/inbox",
            "https://bytescape.social/@alice#main-key",
            &sk_hex,
        ).unwrap();

        let params = parse_signature_header(&get_header).unwrap();
        let signing_string = rebuild_signing_string(
            "get",
            "/inbox",
            "mastodon.social",
            &get_date,
            None,
            &params.headers,
        );

        assert!(verify_ed25519_signature(&params.signature, &signing_string, &pem));
    }

    #[test]
    fn test_pem_roundtrip() {
        let (_, pk_bytes) = test_key_pair();
        let pem = crate::activitypub::actor::ed25519_public_key_to_pem(&pk_bytes);
        let extracted = pem_to_pubkey_bytes(&pem).unwrap();
        assert_eq!(extracted, pk_bytes);
    }
}
