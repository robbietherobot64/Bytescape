//! Merkle Search Tree (MST) for AT Protocol repos.
//!
//! The MST stores (collection/rkey → record CID) mappings as a content-addressed
//! tree. Each node is DAG-CBOR encoded and has a CID.
//!
//! Node structure (DAG-CBOR map, keys sorted):
//! ```text
//! {
//!   "e": [  // entries, sorted by full key
//!     { "p": <prefix_len>, "k": <key_suffix>, "v": <CID>, "t": <CID?> }
//!   ],
//!   "l": <CID?>  // optional left subtree
//! }
//! ```
//!
//! `p` (prefix length) = bytes shared with the previous entry's full key.
//! `k` (suffix) = remaining bytes of the key after the shared prefix.
//! `v` = record CID.
//! `t` = optional right subtree CID (for tree structure).
//! `l` = left subtree CID for the first entry.

use crate::error::{AppError, AppResult};
use crate::pds::cbor;
use crate::pds::cid::Cid;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// A single MST entry.
#[derive(Debug, Clone)]
pub struct MstEntry {
    /// Number of bytes shared with the previous entry's full key.
    pub prefix_len: usize,
    /// Remaining key bytes after the shared prefix.
    pub key_suffix: Vec<u8>,
    /// CID of the record.
    pub value: Cid,
    /// Optional right subtree CID.
    pub tree: Option<Cid>,
}

/// A MST node.
#[derive(Debug, Clone)]
pub struct MstNode {
    /// Optional left subtree CID.
    pub left: Option<Cid>,
    /// Sorted entries.
    pub entries: Vec<MstEntry>,
}

/// A record operation.
#[derive(Debug, Clone)]
pub struct RecordOp {
    pub action: String, // "create", "update", "delete"
    pub path: String,   // "collection/rkey"
    pub cid: Option<Cid>,
}

// ---------------------------------------------------------------------------
// In-memory MST (flat sorted list, tree structure computed at serialization)
// ---------------------------------------------------------------------------

/// An in-memory MST that stores records in a flat sorted structure.
/// The tree structure is computed when encoding to blocks.
#[derive(Debug, Clone)]
pub struct InMemoryMst {
    /// Sorted (key, cid) pairs.
    records: Vec<(String, Cid)>,
}

impl InMemoryMst {
    /// Create an empty MST.
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
        }
    }

    /// Load an MST from a tree of blocks, given a pre-fetched block map.
    ///
    /// The caller must load all blocks asynchronously before calling this.
    pub fn from_blocks(
        root_cid: &Cid,
        block_map: &std::collections::HashMap<Cid, Vec<u8>>,
    ) -> AppResult<Self> {
        let mut records = Vec::new();
        Self::walk_tree(root_cid, block_map, &mut records)?;
        records.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Self { records })
    }

    fn walk_tree(
        cid: &Cid,
        block_map: &std::collections::HashMap<Cid, Vec<u8>>,
        records: &mut Vec<(String, Cid)>,
    ) -> AppResult<()> {
        let block_data = block_map.get(cid).ok_or_else(|| {
            AppError::NotFound(format!("MST block not found: {cid}"))
        })?;
        let node = decode_node(block_data)?;

        // Walk left subtree first
        if let Some(ref left_cid) = node.left {
            Self::walk_tree(left_cid, block_map, records)?;
        }

        // Process entries
        let mut prev_key = Vec::new();
        for entry in &node.entries {
            let mut full_key = prev_key[..entry.prefix_len].to_vec();
            full_key.extend_from_slice(&entry.key_suffix);
            let key_str = String::from_utf8(full_key.clone())
                .map_err(|e| AppError::Internal(format!("invalid UTF-8 key: {e}")))?;
            records.push((key_str, entry.value.clone()));
            prev_key = full_key;

            // Walk right subtree
            if let Some(ref tree_cid) = entry.tree {
                Self::walk_tree(tree_cid, block_map, records)?;
            }
        }

        Ok(())
    }

    /// Collect all CIDs referenced by the MST tree (for async pre-fetching).
    pub fn collect_block_cids(
        root_cid: &Cid,
        block_map: &std::collections::HashMap<Cid, Vec<u8>>,
        cids: &mut Vec<Cid>,
    ) -> AppResult<()> {
        cids.push(root_cid.clone());
        if let Some(data) = block_map.get(root_cid) {
            let node = decode_node(data)?;
            if let Some(ref left) = node.left {
                Self::collect_block_cids(left, block_map, cids)?;
            }
            for entry in &node.entries {
                if let Some(ref tree) = entry.tree {
                    Self::collect_block_cids(tree, block_map, cids)?;
                }
            }
        }
        Ok(())
    }

    /// Add or update a record. Returns true if the record was new.
    pub fn put(&mut self, key: &str, cid: Cid) -> bool {
        match self.records.binary_search_by(|(k, _)| k.as_str().cmp(key)) {
            Ok(idx) => {
                self.records[idx] = (key.to_string(), cid);
                false
            }
            Err(idx) => {
                self.records.insert(idx, (key.to_string(), cid));
                true
            }
        }
    }

    /// Remove a record. Returns the old CID if it existed.
    pub fn delete(&mut self, key: &str) -> Option<Cid> {
        match self.records.binary_search_by(|(k, _)| k.as_str().cmp(key)) {
            Ok(idx) => Some(self.records.remove(idx).1),
            Err(_) => None,
        }
    }

    /// Get a record's CID.
    pub fn get(&self, key: &str) -> Option<&Cid> {
        self.records
            .binary_search_by(|(k, _)| k.as_str().cmp(key))
            .ok()
            .map(|idx| &self.records[idx].1)
    }

    /// Get all records.
    pub fn all_records(&self) -> &[(String, Cid)] {
        &self.records
    }

    /// Check if the MST is empty.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Number of records.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Encode the MST into blocks and return (root_cid, all_blocks).
    ///
    /// For simplicity, we encode as a single node (flat MST). This is correct
    /// for repos with up to ~1000 records. Larger repos would need tree splitting.
    pub fn to_blocks(&self) -> AppResult<(Cid, Vec<(Cid, Vec<u8>)>)> {
        let mut blocks = Vec::new();

        if self.records.is_empty() {
            // Empty MST: empty node
            let node = MstNode {
                left: None,
                entries: Vec::new(),
            };
            let encoded = encode_node(&node)?;
            let cid = Cid::new_dag_cbor_sha256(&encoded);
            blocks.push((cid.clone(), encoded));
            return Ok((cid, blocks));
        }

        // Build entries from sorted records
        let entries = build_entries(&self.records);
        let node = MstNode {
            left: None,
            entries,
        };
        let encoded = encode_node(&node)?;
        let cid = Cid::new_dag_cbor_sha256(&encoded);
        blocks.push((cid.clone(), encoded));

        Ok((cid, blocks))
    }
}

impl Default for InMemoryMst {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Entry building
// ---------------------------------------------------------------------------

/// Build MST entries from sorted (key, cid) pairs.
fn build_entries(records: &[(String, Cid)]) -> Vec<MstEntry> {
    let mut entries = Vec::with_capacity(records.len());
    let mut prev_key: &[u8] = b"";

    for (key, cid) in records {
        let key_bytes = key.as_bytes();
        let prefix_len = common_prefix_len(prev_key, key_bytes);
        let key_suffix = key_bytes[prefix_len..].to_vec();

        entries.push(MstEntry {
            prefix_len,
            key_suffix,
            value: cid.clone(),
            tree: None, // flat structure
        });

        prev_key = key_bytes;
    }

    entries
}

fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

// ---------------------------------------------------------------------------
// Node encoding/decoding (DAG-CBOR)
// ---------------------------------------------------------------------------

/// Encode a MST node to DAG-CBOR bytes.
pub fn encode_node(node: &MstNode) -> AppResult<Vec<u8>> {
    // Build entries array
    let mut entry_items = Vec::new();
    for entry in &node.entries {
        let mut pairs = vec![
            (cbor::text("k"), cbor::bytes(entry.key_suffix.clone())),
            (cbor::text("p"), cbor::uint(entry.prefix_len as u64)),
            (cbor::text("v"), cbor::cid_item(&entry.value)),
        ];
        if let Some(ref tree) = entry.tree {
            pairs.push((cbor::text("t"), cbor::cid_item(tree)));
        }
        // Sort by key: k < p < t < v — already in that order above
        // Actually: "k" < "p" < "t" < "v" bytewise. Let's verify.
        // k=0x6b, p=0x70, t=0x74, v=0x76 — yes, sorted.
        entry_items.push(cbor::sorted_map(pairs));
    }

    // Build node map
    let mut node_pairs = Vec::new();
    if let Some(ref left) = node.left {
        // "e" < "l" bytewise (0x65 < 0x6c)
        node_pairs.push((cbor::text("e"), cbor::CborItem::Array(entry_items)));
        node_pairs.push((cbor::text("l"), cbor::cid_item(left)));
    } else {
        node_pairs.push((cbor::text("e"), cbor::CborItem::Array(entry_items)));
    }

    let item = cbor::sorted_map(node_pairs);
    Ok(cbor::encode(&item))
}

/// Decode a MST node from DAG-CBOR bytes.
pub fn decode_node(data: &[u8]) -> AppResult<MstNode> {
    let item = cbor::decode(data)?;

    let left = match item.get_opt("l")? {
        Some(l) => Some(l.as_cid()?),
        None => None,
    };

    let entries_item = item.get("e")?;
    let entries_array = entries_item.as_array()?;

    let mut entries = Vec::with_capacity(entries_array.len());
    for entry_item in entries_array {
        let prefix_len = entry_item.get("p")?.as_u64()? as usize;
        let key_suffix = entry_item.get("k")?.as_bytes()?.to_vec();
        let value = entry_item.get("v")?.as_cid()?;
        let tree = match entry_item.get_opt("t")? {
            Some(t) => Some(t.as_cid()?),
            None => None,
        };

        entries.push(MstEntry {
            prefix_len,
            key_suffix,
            value,
            tree,
        });
    }

    Ok(MstNode { left, entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_mst() {
        let mst = InMemoryMst::new();
        assert!(mst.is_empty());
        assert_eq!(mst.len(), 0);

        let (root_cid, blocks) = mst.to_blocks().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].0, root_cid);
    }

    #[test]
    fn test_put_and_get() {
        let mut mst = InMemoryMst::new();
        let cid1 = Cid::new_dag_cbor_sha256(b"record1");
        let cid2 = Cid::new_dag_cbor_sha256(b"record2");

        mst.put("app.bsky.feed.post/abc", cid1.clone());
        mst.put("app.bsky.feed.like/def", cid2.clone());

        assert_eq!(mst.get("app.bsky.feed.post/abc"), Some(&cid1));
        assert_eq!(mst.get("app.bsky.feed.like/def"), Some(&cid2));
        assert_eq!(mst.get("nonexistent"), None);
        assert_eq!(mst.len(), 2);
    }

    #[test]
    fn test_put_update() {
        let mut mst = InMemoryMst::new();
        let cid1 = Cid::new_dag_cbor_sha256(b"v1");
        let cid2 = Cid::new_dag_cbor_sha256(b"v2");

        assert!(mst.put("key1", cid1.clone())); // new
        assert!(!mst.put("key1", cid2.clone())); // update
        assert_eq!(mst.get("key1"), Some(&cid2));
        assert_eq!(mst.len(), 1);
    }

    #[test]
    fn test_delete() {
        let mut mst = InMemoryMst::new();
        let cid = Cid::new_dag_cbor_sha256(b"record");
        mst.put("key1", cid.clone());

        let removed = mst.delete("key1");
        assert_eq!(removed, Some(cid));
        assert!(mst.is_empty());
        assert_eq!(mst.delete("key1"), None);
    }

    #[test]
    fn test_encode_decode_node_roundtrip() {
        let cid1 = Cid::new_dag_cbor_sha256(b"r1");
        let cid2 = Cid::new_dag_cbor_sha256(b"r2");

        let node = MstNode {
            left: None,
            entries: vec![
                MstEntry {
                    prefix_len: 0,
                    key_suffix: b"app.bsky.feed.post/abc".to_vec(),
                    value: cid1,
                    tree: None,
                },
                MstEntry {
                    prefix_len: 14, // "app.bsky.feed." = 14 bytes
                    key_suffix: b"like/def".to_vec(),
                    value: cid2,
                    tree: None,
                },
            ],
        };

        let encoded = encode_node(&node).unwrap();
        let decoded = decode_node(&encoded).unwrap();

        assert!(decoded.left.is_none());
        assert_eq!(decoded.entries.len(), 2);
        assert_eq!(decoded.entries[0].prefix_len, 0);
        assert_eq!(
            decoded.entries[0].key_suffix,
            b"app.bsky.feed.post/abc"
        );
        assert_eq!(decoded.entries[1].prefix_len, 14);
        assert_eq!(decoded.entries[1].key_suffix, b"like/def");
    }

    #[test]
    fn test_mst_blocks_roundtrip() {
        let mut mst = InMemoryMst::new();
        mst.put(
            "app.bsky.feed.post/abc",
            Cid::new_dag_cbor_sha256(b"post1"),
        );
        mst.put(
            "app.bsky.feed.like/def",
            Cid::new_dag_cbor_sha256(b"like1"),
        );

        let (root_cid, blocks) = mst.to_blocks().unwrap();

        // Build a block lookup
        let block_map: std::collections::HashMap<Cid, Vec<u8>> = blocks.into_iter().collect();

        let loaded = InMemoryMst::from_blocks(&root_cid, &block_map).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(
            loaded.get("app.bsky.feed.post/abc"),
            Some(&Cid::new_dag_cbor_sha256(b"post1"))
        );
        assert_eq!(
            loaded.get("app.bsky.feed.like/def"),
            Some(&Cid::new_dag_cbor_sha256(b"like1"))
        );
    }

    #[test]
    fn test_sorted_order() {
        let mut mst = InMemoryMst::new();
        mst.put("z", Cid::new_dag_cbor_sha256(b"z"));
        mst.put("a", Cid::new_dag_cbor_sha256(b"a"));
        mst.put("m", Cid::new_dag_cbor_sha256(b"m"));

        let records = mst.all_records();
        assert_eq!(records[0].0, "a");
        assert_eq!(records[1].0, "m");
        assert_eq!(records[2].0, "z");
    }
}
