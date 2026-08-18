//! CIDv1 implementation for AT Protocol content-addressed blocks.
//!
//! CIDv1 = version(1) + codec(dag-cbor 0x71) + multihash(SHA-256 0x12, 32 bytes).
//! Encoded as base32 lowercase for string representation.

use crate::error::{AppError, AppResult};

/// CIDv1 with dag-cbor codec and SHA-256 multihash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cid {
    /// The raw CID bytes (version + codec + multihash).
    bytes: Vec<u8>,
}

/// Codec for DAG-CBOR (0x71).
const DAG_CBOR_CODEC: u64 = 0x71;

/// Multihash code for SHA-256 (0x12).
const SHA256_CODE: u64 = 0x12;

/// SHA-256 digest length (32 bytes).
const SHA256_LEN: u64 = 32;

impl Cid {
    /// Create a new CIDv1 from data by hashing with SHA-256.
    pub fn new_dag_cbor_sha256(data: &[u8]) -> Self {
        let hash = sha256(data);
        let bytes = Self::build_cidv1_bytes(DAG_CBOR_CODEC, SHA256_CODE, &hash);
        Self { bytes }
    }

    /// Create a CID from raw bytes (e.g. parsed from CBOR or CAR).
    pub fn from_bytes(raw: &[u8]) -> AppResult<Self> {
        if raw.is_empty() {
            return Err(AppError::Internal("empty CID bytes".into()));
        }
        // Validate: must start with version 1 (varint 1)
        let (version, rest) = decode_varint(raw);
        if version != 1 {
            return Err(AppError::Internal(format!(
                "expected CIDv1, got version {version}"
            )));
        }
        // codec
        let (_codec, rest) = decode_varint(rest);
        // multihash code
        let (mh_code, rest) = decode_varint(rest);
        if mh_code != SHA256_CODE {
            return Err(AppError::Internal(format!(
                "unsupported multihash code: {mh_code:#x}"
            )));
        }
        // multihash length
        let (mh_len, _rest) = decode_varint(rest);
        if mh_len != SHA256_LEN {
            return Err(AppError::Internal(format!(
                "unexpected hash length: {mh_len}"
            )));
        }
        Ok(Self {
            bytes: raw.to_vec(),
        })
    }

    /// Get the raw CID bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Encode as a base32 lowercase string (prefixed with 'b').
    pub fn to_string(&self) -> String {
        // base32-lowercase, no padding, prefixed with 'b'
        format!("b{}", base32_lower_nopad(&self.bytes))
    }

    /// Parse a CID from a base32 string (with 'b' prefix).
    pub fn from_string(s: &str) -> AppResult<Self> {
        let s = s.strip_prefix('b').unwrap_or(s);
        let bytes = decode_base32_lower(s)?;
        Self::from_bytes(&bytes)
    }

    // Private helpers

    fn build_cidv1_bytes(codec: u64, mh_code: u64, hash: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        encode_varint(&mut bytes, 1); // version
        encode_varint(&mut bytes, codec);
        encode_varint(&mut bytes, mh_code);
        encode_varint(&mut bytes, hash.len() as u64);
        bytes.extend_from_slice(hash);
        bytes
    }
}

impl std::fmt::Display for Cid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

impl serde::Serialize for Cid {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Serialize as the raw bytes (for CBOR encoding)
        serializer.serialize_bytes(self.as_bytes())
    }
}

// ---------------------------------------------------------------------------
// SHA-256 (no external dep needed)
// ---------------------------------------------------------------------------

/// Public SHA-256 hash function (used by commit signing).
pub fn sha256_for_signing(data: &[u8]) -> [u8; 32] {
    sha256_compress(data)
}

fn sha256(data: &[u8]) -> [u8; 32] {
    sha256_compress(data)
}

/// Minimal SHA-256 implementation (FIPS 180-4).
fn sha256_compress(message: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    // Pre-processing: padding
    let bit_len = (message.len() as u64) * 8;
    let mut msg = message.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    // Process each 512-bit block
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(
                chunk[i * 4..(i + 1) * 4].try_into().expect("chunk is 64 bytes — 4-byte slices always convert"),
            );
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut result = [0u8; 32];
    for i in 0..8 {
        result[i * 4..(i + 1) * 4].copy_from_slice(&h[i].to_be_bytes());
    }
    result
}

// ---------------------------------------------------------------------------
// Varint encoding (unsigned LEB128)
// ---------------------------------------------------------------------------

fn encode_varint(buf: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn decode_varint(data: &[u8]) -> (u64, &[u8]) {
    let mut result: u64 = 0;
    let mut shift = 0;
    let mut i = 0;
    loop {
        if i >= data.len() {
            break;
        }
        let byte = data[i];
        result |= ((byte & 0x7f) as u64) << shift;
        i += 1;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    (result, &data[i..])
}

// ---------------------------------------------------------------------------
// Base32 lowercase (RFC 4648, no padding)
// ---------------------------------------------------------------------------

const BASE32_ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

fn base32_lower_nopad(data: &[u8]) -> String {
    let mut result = String::new();
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in data {
        buf = (buf << 8) | (byte as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((buf >> bits) & 0x1f) as usize;
            result.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits > 0 {
        let idx = ((buf << (5 - bits)) & 0x1f) as usize;
        result.push(BASE32_ALPHABET[idx] as char);
    }
    result
}

fn decode_base32_lower(s: &str) -> AppResult<Vec<u8>> {
    let mut result = Vec::new();
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for ch in s.chars() {
        let val = match ch {
            'a'..='z' => (ch as u32) - ('a' as u32),
            '2'..='7' => (ch as u32) - ('2' as u32) + 26,
            _ => return Err(AppError::Internal(format!("invalid base32 char: {ch}"))),
        };
        buf = (buf << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            result.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cid_roundtrip() {
        let data = b"hello world";
        let cid = Cid::new_dag_cbor_sha256(data);
        let s = cid.to_string();
        assert!(s.starts_with('b'));
        let parsed = Cid::from_string(&s).unwrap();
        assert_eq!(cid, parsed);
    }

    #[test]
    fn test_cid_bytes_roundtrip() {
        let data = b"test data for cid";
        let cid = Cid::new_dag_cbor_sha256(data);
        let bytes = cid.as_bytes().to_vec();
        let parsed = Cid::from_bytes(&bytes).unwrap();
        assert_eq!(cid, parsed);
    }

    #[test]
    fn test_cid_deterministic() {
        let data = b"deterministic test";
        let cid1 = Cid::new_dag_cbor_sha256(data);
        let cid2 = Cid::new_dag_cbor_sha256(data);
        assert_eq!(cid1, cid2);
    }

    #[test]
    fn test_cid_different_data_different_cid() {
        let cid1 = Cid::new_dag_cbor_sha256(b"data1");
        let cid2 = Cid::new_dag_cbor_sha256(b"data2");
        assert_ne!(cid1, cid2);
    }

    #[test]
    fn test_sha256_known_vector() {
        // SHA-256("") = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
        let hash = sha256(b"");
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_cid_from_bytes_valid() {
        let cid = Cid::new_dag_cbor_sha256(b"test");
        let bytes = cid.as_bytes();
        // CIDv1 should start with varint 1
        assert_eq!(bytes[0], 1);
        // Next should be dag-cbor codec (0x71)
        assert_eq!(bytes[1], 0x71);
        // Next should be SHA-256 code (0x12)
        assert_eq!(bytes[2], 0x12);
        // Next should be length 32
        assert_eq!(bytes[3], 32);
        // Total length: 1 + 1 + 1 + 1 + 32 = 36
        assert_eq!(bytes.len(), 36);
    }
}
