//! DAG-CBOR encoder/decoder for AT Protocol repo blocks.
//!
//! Implements deterministic CBOR encoding (RFC 7049) with:
//! - Map keys sorted bytewise
//! - Minimal integer encoding
//! - No indefinite-length items
//! - CID values encoded as tag 42 + byte string

use crate::error::{AppError, AppResult};
use crate::pds::cid::Cid;

// ---------------------------------------------------------------------------
// CBOR Item (intermediate representation for decoding)
// ---------------------------------------------------------------------------

/// A decoded CBOR item.
#[derive(Debug, Clone, PartialEq)]
pub enum CborItem {
    Unsigned(u64),
    Negative(i64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborItem>),
    Map(Vec<(CborItem, CborItem)>),
    Tag(u64, Box<CborItem>),
    Bool(bool),
    Null,
}

impl CborItem {
    pub fn as_u64(&self) -> AppResult<u64> {
        match self {
            CborItem::Unsigned(v) => Ok(*v),
            CborItem::Negative(v) => {
                if *v >= 0 {
                    Ok(*v as u64)
                } else {
                    Err(AppError::Internal(format!("expected non-negative, got {v}")))
                }
            }
            _ => Err(AppError::Internal("expected unsigned integer".into())),
        }
    }

    pub fn as_i64(&self) -> AppResult<i64> {
        match self {
            CborItem::Unsigned(v) => Ok(*v as i64),
            CborItem::Negative(v) => Ok(*v),
            _ => Err(AppError::Internal("expected integer".into())),
        }
    }

    pub fn as_bytes(&self) -> AppResult<&[u8]> {
        match self {
            CborItem::Bytes(v) => Ok(v),
            _ => Err(AppError::Internal("expected bytes".into())),
        }
    }

    pub fn as_text(&self) -> AppResult<&str> {
        match self {
            CborItem::Text(v) => Ok(v),
            _ => Err(AppError::Internal("expected text".into())),
        }
    }

    pub fn as_array(&self) -> AppResult<&[CborItem]> {
        match self {
            CborItem::Array(v) => Ok(v),
            _ => Err(AppError::Internal("expected array".into())),
        }
    }

    pub fn as_map(&self) -> AppResult<&[(CborItem, CborItem)]> {
        match self {
            CborItem::Map(v) => Ok(v),
            _ => Err(AppError::Internal("expected map".into())),
        }
    }

    /// Get a map value by text key.
    pub fn get(&self, key: &str) -> AppResult<&CborItem> {
        let map = self.as_map()?;
        map.iter()
            .find(|(k, _)| matches!(k, CborItem::Text(s) if s == key))
            .map(|(_, v)| v)
            .ok_or_else(|| AppError::Internal(format!("missing key '{key}'")))
    }

    /// Get an optional map value by text key.
    pub fn get_opt(&self, key: &str) -> AppResult<Option<&CborItem>> {
        let map = self.as_map()?;
        Ok(map
            .iter()
            .find(|(k, _)| matches!(k, CborItem::Text(s) if s == key))
            .map(|(_, v)| v))
    }

    /// Decode a CID from a tag-42 item.
    pub fn as_cid(&self) -> AppResult<Cid> {
        match self {
            CborItem::Tag(42, inner) => match inner.as_ref() {
                CborItem::Bytes(b) => Cid::from_bytes(b),
                _ => Err(AppError::Internal("tag 42 must wrap bytes".into())),
            },
            _ => Err(AppError::Internal("expected CID (tag 42)".into())),
        }
    }

    /// Check if this is null.
    pub fn is_null(&self) -> bool {
        matches!(self, CborItem::Null)
    }
}

// ---------------------------------------------------------------------------
// Encoder
// ---------------------------------------------------------------------------

/// Encode a value to DAG-CBOR bytes.
pub fn encode(item: &CborItem) -> Vec<u8> {
    let mut buf = Vec::new();
    encode_item(&mut buf, item);
    buf
}

fn encode_item(buf: &mut Vec<u8>, item: &CborItem) {
    match item {
        CborItem::Unsigned(v) => encode_type_value(buf, 0, *v),
        CborItem::Negative(v) => {
            // CBOR negative: -1 - n, where n >= 0
            if *v >= 0 {
                encode_type_value(buf, 0, *v as u64);
            } else {
                encode_type_value(buf, 1, (-1 - v) as u64);
            }
        }
        CborItem::Bytes(b) => {
            encode_type_value(buf, 2, b.len() as u64);
            buf.extend_from_slice(b);
        }
        CborItem::Text(s) => {
            let bytes = s.as_bytes();
            encode_type_value(buf, 3, bytes.len() as u64);
            buf.extend_from_slice(bytes);
        }
        CborItem::Array(items) => {
            encode_type_value(buf, 4, items.len() as u64);
            for item in items {
                encode_item(buf, item);
            }
        }
        CborItem::Map(pairs) => {
            encode_type_value(buf, 5, pairs.len() as u64);
            // Keys are already sorted (caller's responsibility for DAG-CBOR)
            for (k, v) in pairs {
                encode_item(buf, k);
                encode_item(buf, v);
            }
        }
        CborItem::Tag(tag, inner) => {
            encode_type_value(buf, 6, *tag);
            encode_item(buf, inner);
        }
        CborItem::Bool(b) => {
            buf.push(if *b { 0xf5 } else { 0xf4 });
        }
        CborItem::Null => {
            buf.push(0xf6);
        }
    }
}

fn encode_type_value(buf: &mut Vec<u8>, major: u8, value: u64) {
    let major_shifted = major << 5;
    if value <= 23 {
        buf.push(major_shifted | (value as u8));
    } else if value <= 0xff {
        buf.push(major_shifted | 24);
        buf.push(value as u8);
    } else if value <= 0xffff {
        buf.push(major_shifted | 25);
        buf.extend_from_slice(&(value as u16).to_be_bytes());
    } else if value <= 0xffff_ffff {
        buf.push(major_shifted | 26);
        buf.extend_from_slice(&(value as u32).to_be_bytes());
    } else {
        buf.push(major_shifted | 27);
        buf.extend_from_slice(&value.to_be_bytes());
    }
}

// ---------------------------------------------------------------------------
// Decoder
// ---------------------------------------------------------------------------

/// Decode a DAG-CBOR item from bytes.
pub fn decode(data: &[u8]) -> AppResult<CborItem> {
    let mut reader = CborReader::new(data);
    let item = reader.decode_item()?;
    Ok(item)
}

struct CborReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> CborReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_byte(&mut self) -> AppResult<u8> {
        if self.pos >= self.data.len() {
            return Err(AppError::Internal("unexpected end of CBOR data".into()));
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, n: usize) -> AppResult<&'a [u8]> {
        if self.pos + n > self.data.len() {
            return Err(AppError::Internal("unexpected end of CBOR data".into()));
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn decode_item(&mut self) -> AppResult<CborItem> {
        let initial = self.read_byte()?;
        let major = initial >> 5;
        let additional = initial & 0x1f;

        let value = self.decode_u64(additional)?;

        match major {
            0 => Ok(CborItem::Unsigned(value)),
            1 => Ok(CborItem::Negative(-1 - (value as i64))),
            2 => {
                let bytes = self.read_bytes(value as usize)?;
                Ok(CborItem::Bytes(bytes.to_vec()))
            }
            3 => {
                let bytes = self.read_bytes(value as usize)?;
                let s = std::str::from_utf8(bytes)
                    .map_err(|_| AppError::Internal("invalid UTF-8 in CBOR text".into()))?;
                Ok(CborItem::Text(s.to_string()))
            }
            4 => {
                let len = value as usize;
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(self.decode_item()?);
                }
                Ok(CborItem::Array(items))
            }
            5 => {
                let len = value as usize;
                let mut pairs = Vec::with_capacity(len);
                for _ in 0..len {
                    let key = self.decode_item()?;
                    let val = self.decode_item()?;
                    pairs.push((key, val));
                }
                Ok(CborItem::Map(pairs))
            }
            6 => {
                let inner = self.decode_item()?;
                Ok(CborItem::Tag(value, Box::new(inner)))
            }
            7 => match additional {
                20 => Ok(CborItem::Bool(false)),
                21 => Ok(CborItem::Bool(true)),
                22 => Ok(CborItem::Null),
                _ => Err(AppError::Internal(format!(
                    "unsupported CBOR simple value: {additional}"
                ))),
            },
            _ => Err(AppError::Internal(format!("unknown CBOR major type: {major}"))),
        }
    }

    fn decode_u64(&mut self, additional: u8) -> AppResult<u64> {
        match additional {
            0..=23 => Ok(additional as u64),
            24 => Ok(self.read_byte()? as u64),
            25 => {
                let b = self.read_bytes(2)?;
                Ok(u16::from_be_bytes(b.try_into().expect("read_bytes(2) returns exactly 2 bytes")) as u64)
            }
            26 => {
                let b = self.read_bytes(4)?;
                Ok(u32::from_be_bytes(b.try_into().expect("read_bytes(4) returns exactly 4 bytes")) as u64)
            }
            27 => {
                let b = self.read_bytes(8)?;
                Ok(u64::from_be_bytes(b.try_into().expect("read_bytes(8) returns exactly 8 bytes")))
            }
            _ => Err(AppError::Internal(format!(
                "invalid CBOR additional info: {additional}"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers for building DAG-CBOR items
// ---------------------------------------------------------------------------

/// Create a CID item (tag 42 wrapping the CID bytes).
pub fn cid_item(cid: &Cid) -> CborItem {
    CborItem::Tag(42, Box::new(CborItem::Bytes(cid.as_bytes().to_vec())))
}

/// Create a sorted map from pairs. Keys must be provided in sorted order.
/// Use this to ensure DAG-CBOR compliance.
pub fn sorted_map(pairs: Vec<(CborItem, CborItem)>) -> CborItem {
    // Verify sorted order
    for i in 1..pairs.len() {
        let prev = encode(&pairs[i - 1].0);
        let curr = encode(&pairs[i].0);
        debug_assert!(
            prev <= curr,
            "CBOR map keys not sorted: {:?} > {:?}",
            pairs[i - 1].0,
            pairs[i].0
        );
    }
    CborItem::Map(pairs)
}

/// Encode a text string.
pub fn text(s: &str) -> CborItem {
    CborItem::Text(s.to_string())
}

/// Encode bytes.
pub fn bytes(b: Vec<u8>) -> CborItem {
    CborItem::Bytes(b)
}

/// Encode an unsigned integer.
pub fn uint(v: u64) -> CborItem {
    CborItem::Unsigned(v)
}

/// Encode null.
pub fn null() -> CborItem {
    CborItem::Null
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_unsigned() {
        let item = CborItem::Unsigned(42);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_roundtrip_text() {
        let item = CborItem::Text("hello".to_string());
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_roundtrip_bytes() {
        let item = CborItem::Bytes(vec![1, 2, 3]);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_roundtrip_array() {
        let item = CborItem::Array(vec![
            CborItem::Unsigned(1),
            CborItem::Text("two".to_string()),
        ]);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_roundtrip_map() {
        let item = sorted_map(vec![
            (text("a"), uint(1)),
            (text("b"), uint(2)),
        ]);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_roundtrip_tag42_cid() {
        let cid = Cid::new_dag_cbor_sha256(b"test");
        let item = cid_item(&cid);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        let decoded_cid = decoded.as_cid().unwrap();
        assert_eq!(cid, decoded_cid);
    }

    #[test]
    fn test_negative_integer() {
        let item = CborItem::Negative(-1);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }

    #[test]
    fn test_bool_and_null() {
        for item in [CborItem::Bool(true), CborItem::Bool(false), CborItem::Null] {
            let encoded = encode(&item);
            let decoded = decode(&encoded).unwrap();
            assert_eq!(item, decoded);
        }
    }

    #[test]
    fn test_large_unsigned() {
        let item = CborItem::Unsigned(1_000_000);
        let encoded = encode(&item);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(item, decoded);
    }
}
