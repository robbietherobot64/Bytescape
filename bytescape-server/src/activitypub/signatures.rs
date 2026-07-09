//! HTTP Signatures for ActivityPub federation (draft-cavage-http-signatures-12).
//!
//! Every outbound request is signed with the actor's key (RSA preferred for
//! Mastodon compatibility, Ed25519 as fallback), and every inbound request's
//! signature is verified against the sender's public key.
//!
//! Uses `rsa` crate for RSA operations and `ed25519-dalek` for Ed25519.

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
    // Include port in host if present (HTTP Signatures spec requires the Host header value,
    // which includes the port for non-standard ports)
    let host = if let Some(port) = parsed.port() {
        format!("{}:{}", host, port)
    } else {
        host.to_string()
    };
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
/// Uses RSA if available (Mastodon-compatible), falls back to Ed25519.
pub async fn signed_post(
    http: &reqwest::Client,
    inbox_url: &str,
    body: &str,
    actor: &ActorRow,
) -> Result<reqwest::Response, Box<dyn std::error::Error + Send + Sync>> {
    let domain = &actor.domain;
    let key_id = format!("https://{}/@{}#main-key", domain, actor.username);

    let (signature, date) = if let Some(rsa_priv) = &actor.rsa_private_key {
        rsa_sign_post_request(inbox_url, body.as_bytes(), &key_id, rsa_priv)?
    } else {
        sign_post_request(inbox_url, body.as_bytes(), &key_id, &actor.public_key)?
    };

    tracing::info!(
        "signed_post: to={} key_id={} sig_len={} body_len={}",
        inbox_url, key_id, signature.len(), body.len()
    );

    let digest_b64 = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(body.as_bytes()));

    let resp = http
        .post(inbox_url)
        .header("Content-Type", "application/activity+json")
        .header("Accept", "application/activity+json")
        .header("User-Agent", "Bytescape/1.0")
        .header("Signature", &signature)
        .header("Date", &date)
        .header("Digest", format!("SHA-256={}", digest_b64))
        .body(body.to_string())
        .send()
        .await?;

    tracing::info!("signed_post: response status={}", resp.status());

    Ok(resp)
}

/// Send a signed HTTP GET request using an actor's key.
/// Required for instances with "secure mode" (authorized fetch) like GoToSocial.
pub async fn signed_get(
    http: &reqwest::Client,
    target_url: &str,
    actor: &ActorRow,
) -> Result<reqwest::Response, Box<dyn std::error::Error + Send + Sync>> {
    let domain = &actor.domain;
    let key_id = format!("https://{}/@{}#main-key", domain, actor.username);

    let (signature, date) = if let Some(rsa_priv) = &actor.rsa_private_key {
        rsa_sign_get_request(target_url, &key_id, rsa_priv)?
    } else {
        sign_get_request(target_url, &key_id, &actor.public_key)?
    };

    let resp = http
        .get(target_url)
        .header("Accept", "application/activity+json")
        .header("Signature", &signature)
        .header("Date", &date)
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
    // Include port in host if present (HTTP Signatures spec requires the Host header value,
    // which includes the port for non-standard ports)
    let host = if let Some(port) = parsed.port() {
        format!("{}:{}", host, port)
    } else {
        host.to_string()
    };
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

/// Verify an incoming HTTP Signature using RSA-SHA256 (PKCS#1 v1.5).
/// Used for verifying signatures from Mastodon and other AP implementations.
pub fn verify_rsa_signature(
    signature_b64: &str,
    signing_string: &str,
    public_key_pem: &str,
) -> bool {
    use rsa::pkcs1::DecodeRsaPublicKey;
    use rsa::pkcs1v15::VerifyingKey;
    use rsa::signature::Verifier;

    let sig_bytes = match base64::engine::general_purpose::STANDARD.decode(signature_b64) {
        Ok(b) => b,
        Err(_) => return false,
    };

    let public_key = match rsa::RsaPublicKey::from_pkcs1_pem(public_key_pem) {
        Ok(k) => k,
        Err(_) => return false,
    };

    let signature = match rsa::pkcs1v15::Signature::try_from(sig_bytes.as_slice()) {
        Ok(s) => s,
        Err(_) => return false,
    };

    let verifier = VerifyingKey::<Sha256>::new(public_key);
    verifier.verify(signing_string.as_bytes(), &signature).is_ok()
}

/// Sign an outgoing POST request body with an RSA key (PKCS#1 v1.5, RSA-SHA256).
pub fn rsa_sign_post_request(
    target_url: &str,
    body: &[u8],
    key_id: &str,
    rsa_private_key_pem: &str,
) -> Result<(String, String), String> {
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs1v15::SigningKey;
    use rsa::signature::{Signer, SignatureEncoding};

    let parsed = url::Url::parse(target_url)
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed.host_str().unwrap_or("bytescape.social");
    // Include port in host if present (HTTP Signatures spec requires the Host header value,
    // which includes the port for non-standard ports)
    let host = if let Some(port) = parsed.port() {
        format!("{}:{}", host, port)
    } else {
        host.to_string()
    };
    let path = parsed.path();

    let body_digest = Sha256::digest(body);
    let digest_b64 = base64::engine::general_purpose::STANDARD.encode(body_digest);
    let digest_header = format!("SHA-256={}", digest_b64);

    let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();

    let signing_string = format!(
        "(request-target): post {}\nhost: {}\ndate: {}\ndigest: {}",
        path, host, date, digest_header
    );

    let private_key = rsa::RsaPrivateKey::from_pkcs1_pem(rsa_private_key_pem)
        .map_err(|e| format!("Invalid RSA private key: {}", e))?;

    let signing_key = SigningKey::<Sha256>::new(private_key);
    let signature = signing_key.sign(signing_string.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());

    let signature_header = format!(
        r#"keyId="{}",algorithm="rsa-sha256",headers="(request-target) host date digest",signature="{}""#,
        key_id, sig_b64
    );

    Ok((signature_header, date))
}

/// Sign an outgoing GET request with an RSA key (PKCS#1 v1.5, RSA-SHA256).
pub fn rsa_sign_get_request(
    target_url: &str,
    key_id: &str,
    rsa_private_key_pem: &str,
) -> Result<(String, String), String> {
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs1v15::SigningKey;
    use rsa::signature::{Signer, SignatureEncoding};

    let parsed = url::Url::parse(target_url)
        .map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed.host_str().unwrap_or("bytescape.social");
    // Include port in host if present (HTTP Signatures spec requires the Host header value,
    // which includes the port for non-standard ports)
    let host = if let Some(port) = parsed.port() {
        format!("{}:{}", host, port)
    } else {
        host.to_string()
    };
    let path = parsed.path();

    let date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();

    let signing_string = format!(
        "(request-target): get {}\nhost: {}\ndate: {}",
        path, host, date
    );

    let private_key = rsa::RsaPrivateKey::from_pkcs1_pem(rsa_private_key_pem)
        .map_err(|e| format!("Invalid RSA private key: {}", e))?;

    let signing_key = SigningKey::<Sha256>::new(private_key);
    let signature = signing_key.sign(signing_string.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());

    let signature_header = format!(
        r#"keyId="{}",algorithm="rsa-sha256",headers="(request-target) host date",signature="{}""#,
        key_id, sig_b64
    );

    Ok((signature_header, date))
}

/// Generate a new RSA-2048 keypair for HTTP Signatures.
/// Returns (private_key_pem, public_key_pem). Private key is PKCS#1,
/// public key is PKCS#8/SPKI (required by GoToSocial, Mastodon, etc.).
pub fn generate_rsa_keypair() -> Result<(String, String), String> {
    use rsa::pkcs1::EncodeRsaPrivateKey;
    use rsa::pkcs8::EncodePublicKey;
    use rsa::RsaPrivateKey;
    use rsa::rand_core::OsRng;

    let private_key = RsaPrivateKey::new(&mut OsRng, 2048)
        .map_err(|e| format!("RSA key generation failed: {}", e))?;
    let public_key = private_key.to_public_key();

    let private_pem = private_key.to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
        .map_err(|e| format!("Failed to encode private key: {}", e))?;
    let public_pem = public_key.to_public_key_pem(rsa::pkcs8::LineEnding::LF)
        .map_err(|e| format!("Failed to encode public key: {}", e))?;

    // to_pkcs1_pem returns Zeroizing<String>, convert to plain String
    Ok((private_pem.to_string(), public_pem.to_string()))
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
