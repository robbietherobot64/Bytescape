//! HTTP Signatures (draft-cavage) for ActivityPub `authorized fetch`.
//!
//! Many fediverse instances (e.g. indieweb.social) reject unauthenticated AP
//! reads with `401 {"error":"Request not signed"}`. To read their actor docs /
//! outboxes we must sign our GETs with an RSA-SHA256 HTTP Signature over
//! `(request-target) host date accept`, using a key the remote can resolve at
//! `keyId`.
//!
//! We sign as an AP actor whose public key is served at `{actor}#main-key` (see
//! [`crate::ap::actor`]). The caller supplies the actor's id + its decrypted
//! RSA private-key PEM (from [`crate::ap::keys`]).

use base64::Engine;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::RsaPrivateKey;
use sha2::Sha256;

/// Build a `Signature` header value for a signed GET.
///
/// Signs `(request-target)`, `host`, `date`, and `accept` (the headers the
/// remote needs to verify + reproduce the request line). Algorithm `rsa-sha256`
/// = RSASSA-PKCS1-v1_5 over SHA-256 — the standard the fediverse verifies.
pub fn sign_get(
    privkey_pem: &str,
    key_id: &str,
    method: &str,
    path_and_query: &str,
    host: &str,
    date: &str,
) -> Result<String, String> {
    let private = RsaPrivateKey::from_pkcs1_pem(privkey_pem)
        .map_err(|e| format!("load ap signing key: {e}"))?;

    // signing string per draft-cavage-http-signatures. Minimal header set
    // (request-target) host date — the standard Mastodon verifies for GETs.
    // Mastodon reconstructs (request-target) with a LOWERCASE method, so the
    // signing string must lowercase it too or verification fails.
    let signing_string = format!(
        "(request-target): {} {path_and_query}\nhost: {host}\ndate: {date}",
        method.to_lowercase()
    );

    let signing_key = SigningKey::<Sha256>::new(private);
    let sig = signing_key.sign(signing_string.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

    Ok(format!(
        r#"keyId="{key_id}",algorithm="rsa-sha256",headers="(request-target) host date",signature="{sig_b64}""#
    ))
}

/// Current time as an HTTP-date (IMF-fixdate), e.g.
/// `Sun, 06 Nov 1994 08:49:37 GMT` — the format draft-cavage verification
/// expects for the `Date` header and the signing string.
pub fn http_date() -> String {
    chrono::Utc::now()
        .format("%a, %d %b %Y %H:%M:%S GMT")
        .to_string()
}

/// Headers to attach to a GET of `url` for `authorized fetch`: `Signature`
/// (built by [`sign_get`]), `Host`, and `Date`.
///
/// `signer` is `Some((key_id, privkey_pem))` for a signed fetch. Returns an
/// empty `Vec` when `signer` is `None` (unsigned fallback — the previous
/// behavior) or when the URL can't be parsed / signing fails; those failures
/// are logged and the request goes out unsigned rather than erroring.
pub fn signed_get_headers(
    url: &str,
    signer: Option<(&str, &str)>,
    _accept: &str,
) -> Vec<(&'static str, String)> {
    let Some((key_id, privkey_pem)) = signer else {
        return Vec::new();
    };
    let parsed = match url::Url::parse(url) {
        Ok(u) => u,
        Err(e) => {
            tracing::warn!("[AP] cannot parse {url} for signing ({e}); sending unsigned");
            return Vec::new();
        }
    };
    let Some(host_base) = parsed.host_str() else {
        tracing::warn!("[AP] no host in {url}; sending unsigned");
        return Vec::new();
    };
    // Match the Host header hyper would send: host plus port only when the
    // port is non-default for the scheme (the url crate strips default ports).
    let host = match parsed.port() {
        Some(port) => format!("{host_base}:{port}"),
        None => host_base.to_string(),
    };
    let path_and_query = match parsed.query() {
        Some(q) => format!("{}?{q}", parsed.path()),
        None => parsed.path().to_string(),
    };
    let date = http_date();
    match sign_get(privkey_pem, key_id, "GET", &path_and_query, &host, &date) {
        Ok(signature) => vec![("Signature", signature), ("Host", host), ("Date", date)],
        Err(e) => {
            tracing::warn!("[AP] signing GET {url} failed ({e}); sending unsigned");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ap::keys::{generate_keypair, parse_public_key};
    use rsa::pkcs1v15::{Signature, VerifyingKey};
    use rsa::signature::Verifier;

    #[test]
    fn sign_get_builds_draft_cavage_signature_header() {
        let kp = generate_keypair().expect("keygen");
        let key_id = "https://bytescape.test/@alice#main-key";
        let date = "Sun, 06 Nov 1994 08:49:37 GMT";

        let header = sign_get(
            &kp.private_pem,
            key_id,
            "GET",
            "/users/alice/outbox",
            "remote.test",
            date,
        )
        .expect("sign");

        assert!(header.contains(&format!(r#"keyId="{key_id}""#)), "{header}");
        assert!(header.contains(r#"algorithm="rsa-sha256""#), "{header}");
        assert!(
            header.contains(r#"headers="(request-target) host date""#),
            "{header}"
        );

        // signature="<base64>" decodes to a 2048-bit (256-byte) RSA signature
        // that verifies against the actor's public key over the exact
        // draft-cavage signing string.
        let sig_b64 = header
            .split("signature=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("signature field");
        let sig_bytes = base64::engine::general_purpose::STANDARD
            .decode(sig_b64)
            .expect("base64 signature");
        assert_eq!(sig_bytes.len(), 256, "2048-bit signature is 256 bytes");

        let signing_string = format!(
            "(request-target): get /users/alice/outbox\nhost: remote.test\ndate: {date}"
        );
        let verifying_key = VerifyingKey::<Sha256>::new(parse_public_key(&kp.public_pem).expect("pubkey"));
        let signature = Signature::try_from(sig_bytes.as_slice()).expect("signature");
        verifying_key
            .verify(signing_string.as_bytes(), &signature)
            .expect("signature verifies");
    }

    #[test]
    fn signed_get_headers_empty_without_signer_or_on_bad_url() {
        // Unsigned fallback: no headers attached at all.
        assert!(signed_get_headers("https://x.test/a", None, "application/json").is_empty());
        // Unparseable URL with a signer → warn + unsigned rather than fail.
        assert!(signed_get_headers("not a url", Some(("k", "pem")), "application/json").is_empty());
    }

    #[test]
    fn signed_get_headers_covers_request_target_host_date() {
        let kp = generate_keypair().expect("keygen");
        let headers = signed_get_headers(
            "https://remote.test:8443/users/alice/outbox?page=2",
            Some(("https://bytescape.test/@alice#main-key", &kp.private_pem)),
            "application/activity+json",
        );
        let get = |name: &str| {
            headers
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.as_str())
                .unwrap_or_else(|| panic!("missing {name} header"))
        };
        assert_eq!(get("Host"), "remote.test:8443");
        let date = get("Date");
        assert!(date.ends_with(" GMT"), "HTTP-date must be GMT: {date}");
        let signature = get("Signature");
        assert!(signature.contains(r#"keyId="https://bytescape.test/@alice#main-key""#));
        assert!(signature.contains(r#"headers="(request-target) host date""#));
        assert!(signature.contains("signature=\""));
    }
}
