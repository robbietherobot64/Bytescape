use serde_json::{json, Value};

/// Build a DID document for a Bytescape-hosted did:web identity.
///
/// Per AT Protocol did:web spec and AD-03:
/// - `id`: did:web:{handle}.{domain}
/// - Verification method with multikey public key
/// - Authentication and assertionMethod referencing the VM
/// - atproto PDS service entry
pub fn build_did_document(did: &str, handle: &str, domain: &str, public_multikey: &str) -> Value {
    let vm_id = format!("{}#atproto", did);
    let service_id = format!("{}#atproto_pds", did);
    let pds_endpoint = format!("https://{}.{}", handle, domain);

    json!({
        "@context": [
            "https://www.w3.org/ns/did/v1",
            "https://w3id.org/security/multikey/v1",
            "https://w3id.org/security/suites/secp256k1-2019/v1"
        ],
        "id": did,
        "verificationMethod": [
            {
                "id": vm_id,
                "type": "Multikey",
                "controller": did,
                "publicKeyMultibase": public_multikey
            }
        ],
        "authentication": [&vm_id],
        "assertionMethod": [&vm_id],
        "service": [
            {
                "id": service_id,
                "type": "AtprotoPersonalDataServer",
                "serviceEndpoint": pds_endpoint
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_did_document_full() {
        let doc = build_did_document(
            "did:web:alice.bytescape.social",
            "alice",
            "bytescape.social",
            "zQ3shP8RkZ4woex2fLWjPwFpA7nFk8tGjHgNp6fZkQ3shP8Rk",
        );

        // ID
        assert_eq!(doc["id"], "did:web:alice.bytescape.social");

        // Context includes DID and multikey contexts
        let ctx = doc["@context"].as_array().unwrap();
        assert!(ctx.contains(&json!("https://www.w3.org/ns/did/v1")));
        assert!(ctx.contains(&json!("https://w3id.org/security/multikey/v1")));

        // Verification method
        let vm = &doc["verificationMethod"][0];
        assert_eq!(vm["id"], "did:web:alice.bytescape.social#atproto");
        assert_eq!(vm["type"], "Multikey");
        assert_eq!(vm["controller"], "did:web:alice.bytescape.social");
        assert_eq!(
            vm["publicKeyMultibase"],
            "zQ3shP8RkZ4woex2fLWjPwFpA7nFk8tGjHgNp6fZkQ3shP8Rk"
        );

        // Authentication and assertionMethod both reference the VM
        assert_eq!(doc["authentication"][0], "did:web:alice.bytescape.social#atproto");
        assert_eq!(doc["assertionMethod"][0], "did:web:alice.bytescape.social#atproto");

        // Service
        let svc = &doc["service"][0];
        assert_eq!(svc["id"], "did:web:alice.bytescape.social#atproto_pds");
        assert_eq!(svc["type"], "AtprotoPersonalDataServer");
        assert_eq!(svc["serviceEndpoint"], "https://alice.bytescape.social");
    }

    #[test]
    fn test_did_document_service_endpoint_format() {
        let doc = build_did_document(
            "did:web:bob.bytescape.social",
            "bob",
            "bytescape.social",
            "zTEST",
        );

        let endpoint = doc["service"][0]["serviceEndpoint"].as_str().unwrap();
        assert!(endpoint.starts_with("https://"));
        assert!(endpoint.contains("bob.bytescape.social"));
    }
}
