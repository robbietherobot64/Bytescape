//! CAR (Content Addressable aRchive) file format for AT Protocol.
//!
//! CARv1 format:
//! - Header: varint-length-prefixed CBOR map `{ roots: [CID], version: 1 }`
//! - Body: pairs of (varint-length-prefixed CID, varint-length-prefixed block bytes)

use crate::error::{AppError, AppResult};
use crate::pds::cid::Cid;
use crate::pds::cbor;

/// Encode a CAR file with the given root CID and blocks.
///
/// Each block is a (CID, data) pair.
pub fn encode_car(root: &Cid, blocks: &[(Cid, Vec<u8>)]) -> Vec<u8> {
    let mut result = Vec::new();

    // Build header: { "roots": [root_cid], "version": 1 }
    let header = cbor::sorted_map(vec![
        (cbor::text("roots"), cbor::CborItem::Array(vec![cbor::cid_item(root)])),
        (cbor::text("version"), cbor::uint(1)),
    ]);
    let header_bytes = cbor::encode(&header);

    // Write header: varint length + header CBOR
    encode_varint_bytes(&mut result, &header_bytes);

    // Write each block: varint(length_of_cid + length_of_data) + cid_bytes + data
    for (cid, data) in blocks {
        let cid_bytes = cid.as_bytes();
        let block_len = cid_bytes.len() + data.len();
        encode_varint_usize(&mut result, block_len);
        result.extend_from_slice(cid_bytes);
        result.extend_from_slice(data);
    }

    result
}

/// Decode a CAR file. Returns (roots, blocks).
pub fn decode_car(data: &[u8]) -> AppResult<(Vec<Cid>, Vec<(Cid, Vec<u8>)>)> {
    let mut pos = 0;

    // Read header
    let (header_bytes, new_pos) = decode_varint_bytes(data, pos)?;
    pos = new_pos;

    let header = cbor::decode(header_bytes)?;
    let roots_item = header.get("roots")?;
    let roots_array = roots_item.as_array()?;
    let mut roots = Vec::new();
    for root_item in roots_array {
        roots.push(root_item.as_cid()?);
    }

    let version = header.get("version")?.as_u64()?;
    if version != 1 {
        return Err(AppError::Internal(format!("unsupported CAR version: {version}")));
    }

    // Read blocks
    let mut blocks = Vec::new();
    while pos < data.len() {
        let (block_bytes, new_pos) = decode_varint_bytes(data, pos)?;
        pos = new_pos;

        if block_bytes.is_empty() {
            break;
        }

        // Parse CID from the start of the block
        // CIDv1 is always 36 bytes (1 + 1 + 1 + 1 + 32)
        // But we need to handle variable-length CIDs
        let cid = find_cid_in_block(block_bytes)?;
        let cid_len = cid.as_bytes().len();
        let block_data = block_bytes[cid_len..].to_vec();
        blocks.push((cid, block_data));
    }

    Ok((roots, blocks))
}

/// Find and parse a CID from the start of a block.
fn find_cid_in_block(data: &[u8]) -> AppResult<Cid> {
    // CIDv1 has a predictable structure:
    // version(1 byte) + codec(1-2 bytes) + multihash_code(1-2 bytes) + hash_len(1 byte) + hash(32 bytes)
    // For the common case (dag-cbor + SHA-256), this is exactly 36 bytes.
    //
    // We need to parse the varint-encoded fields to find the actual CID length.
    let (version, rest) = decode_varint_slice(data);
    if version != 1 {
        return Err(AppError::Internal(format!(
            "expected CIDv1 in CAR block, got version {version}"
        )));
    }

    // Codec varint
    let (_codec, rest) = decode_varint_slice(rest);
    // Multihash code varint
    let (_mh_code, rest) = decode_varint_slice(rest);
    // Hash length varint
    let (hash_len, rest) = decode_varint_slice(rest);

    let cid_len = data.len() - rest.len() + (hash_len as usize);
    if cid_len > data.len() {
        return Err(AppError::Internal("CID extends beyond block data".into()));
    }

    Cid::from_bytes(&data[..cid_len])
}

// ---------------------------------------------------------------------------
// Varint helpers for CAR format (unsigned LEB128)
// ---------------------------------------------------------------------------

fn encode_varint_bytes(buf: &mut Vec<u8>, data: &[u8]) {
    encode_varint_usize(buf, data.len());
    buf.extend_from_slice(data);
}

fn encode_varint_usize(buf: &mut Vec<u8>, mut value: usize) {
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

fn decode_varint_bytes(data: &[u8], pos: usize) -> AppResult<(&[u8], usize)> {
    let (len, mut new_pos) = decode_varint_at(data, pos)?;
    let end = new_pos + len as usize;
    if end > data.len() {
        return Err(AppError::Internal("CAR block extends beyond data".into()));
    }
    let bytes = &data[new_pos..end];
    new_pos = end;
    Ok((bytes, new_pos))
}

fn decode_varint_at(data: &[u8], start: usize) -> AppResult<(u64, usize)> {
    let mut result: u64 = 0;
    let mut shift = 0;
    let mut pos = start;
    loop {
        if pos >= data.len() {
            return Err(AppError::Internal("unexpected end of varint".into()));
        }
        let byte = data[pos];
        result |= ((byte & 0x7f) as u64) << shift;
        pos += 1;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    Ok((result, pos))
}

fn decode_varint_slice(data: &[u8]) -> (u64, &[u8]) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_car_roundtrip() {
        let root = Cid::new_dag_cbor_sha256(b"root");
        let block1_cid = Cid::new_dag_cbor_sha256(b"block1");
        let block2_cid = Cid::new_dag_cbor_sha256(b"block2");

        let blocks = vec![
            (block1_cid.clone(), b"block1 data".to_vec()),
            (block2_cid.clone(), b"block2 data".to_vec()),
        ];

        let car = encode_car(&root, &blocks);
        let (roots, decoded_blocks) = decode_car(&car).unwrap();

        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0], root);
        assert_eq!(decoded_blocks.len(), 2);
        assert_eq!(decoded_blocks[0].0, block1_cid);
        assert_eq!(decoded_blocks[0].1, b"block1 data");
        assert_eq!(decoded_blocks[1].0, block2_cid);
        assert_eq!(decoded_blocks[1].1, b"block2 data");
    }

    #[test]
    fn test_car_empty_blocks() {
        let root = Cid::new_dag_cbor_sha256(b"root");
        let car = encode_car(&root, &[]);
        let (roots, blocks) = decode_car(&car).unwrap();
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0], root);
        assert!(blocks.is_empty());
    }

    #[test]
    fn test_varint_roundtrip() {
        for value in [0, 1, 127, 128, 255, 256, 16383, 16384, 65535, 1_000_000] {
            let mut buf = Vec::new();
            encode_varint_usize(&mut buf, value);
            let (decoded, end) = decode_varint_at(&buf, 0).unwrap();
            assert_eq!(decoded, value as u64);
            assert_eq!(end, buf.len());
        }
    }
}
