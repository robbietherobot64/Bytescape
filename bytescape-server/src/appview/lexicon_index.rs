//! Custom lexicon collection index — cross-collection queries for
//! vault/events/marketplace/groups (BYTES-49).
//!
//! Provides endpoints to query records across related collections using
//! a namespace prefix. For example, `com.bytescape.archive.*` matches
//! `com.bytescape.archive.post`, `com.bytescape.archive.photo`, etc.
//!
//! All queries hit `pds_indexed_records` with collection-prefix filters.
//! The firehose consumer indexes these records automatically — no special
//! handling is needed because the generic record index already covers
//! every collection namespace.
//!
//! Endpoints:
//!   GET /xrpc/com.bytescape.appview.listLexiconRecords
//!   GET /xrpc/com.bytescape.appview.countLexiconRecords
//!   GET /xrpc/com.bytescape.appview.listCustomCollections

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::AppState;

/// The four custom lexicon namespace prefixes that Bytescape indexes.
/// Used by `listCustomCollections` and for validation.
pub const CUSTOM_LEXICON_PREFIXES: &[&str] = &[
    "com.bytescape.archive.",
    "community.lexicon.calendar.",
    "com.bytescape.exchange.",
    "space.bytescape.",
];

/// Check if a collection string matches one of our custom lexicon namespaces.
pub fn is_custom_lexicon_collection(collection: &str) -> bool {
    CUSTOM_LEXICON_PREFIXES
        .iter()
        .any(|prefix| collection.starts_with(prefix))
}

/// Normalize a prefix input: if it's a known short alias, expand it.
/// Otherwise, validate it starts with a known namespace.
fn normalize_prefix(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    // Accept short aliases for convenience
    let prefix = match trimmed {
        "archive" | "vault" => "com.bytescape.archive.",
        "events" | "calendar" => "community.lexicon.calendar.",
        "exchange" | "marketplace" => "com.bytescape.exchange.",
        "groups" | "spaces" => "space.bytescape.",
        other => {
            // Validate it's a known namespace prefix
            if CUSTOM_LEXICON_PREFIXES.iter().any(|p| other.starts_with(p)) {
                other
            } else {
                return Err(AppError::BadRequest(format!(
                    "unknown lexicon prefix: '{other}'. Known prefixes: archive/vault, events/calendar, exchange/marketplace, groups/spaces, or a full namespace prefix"
                )));
            }
        }
    };
    Ok(prefix.to_string())
}

// ============================================================================
// XRPC endpoints
// ============================================================================

/// Query parameters for listLexiconRecords.
#[derive(Debug, Deserialize)]
pub struct ListLexiconRecordsParams {
    /// DID of the repo owner.
    pub did: String,
    /// Collection prefix (short alias or full namespace). Examples:
    /// "archive", "events", "com.bytescape.exchange.", "space.bytescape."
    pub prefix: String,
    /// Optional rkey cursor for pagination.
    pub cursor: Option<String>,
    /// Max records to return (1–100, default 50).
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    50
}

/// Response for listLexiconRecords.
#[derive(Debug, Serialize)]
pub struct ListLexiconRecordsResponse {
    pub records: Vec<LexiconRecordEntry>,
    pub cursor: Option<String>,
}

/// A single record in the lexicon query response.
#[derive(Debug, Serialize)]
pub struct LexiconRecordEntry {
    /// AT URI: at://did/collection/rkey
    pub uri: String,
    pub cid: String,
    pub collection: String,
    pub value: serde_json::Value,
    pub rev: String,
    pub indexed_at: String,
}

/// GET /xrpc/com.bytescape.appview.listLexiconRecords
///
/// Lists records matching a collection prefix for a DID. Supports short
/// aliases ("archive" → "com.bytescape.archive.*", "events" →
/// "community.lexicon.calendar.*", etc.) or full namespace prefixes.
///
/// Returns records across all matching collections, ordered by rkey DESC.
pub async fn list_lexicon_records(
    State(state): State<AppState>,
    Query(params): Query<ListLexiconRecordsParams>,
) -> AppResult<Json<ListLexiconRecordsResponse>> {
    let limit = params.limit.clamp(1, 100);
    let prefix = normalize_prefix(&params.prefix)?;

    let rows = crate::db::pds::PdsIndexedRecordRow::list_by_did_prefix(
        &state.db,
        &params.did,
        &prefix,
        limit + 1,
        params.cursor.as_deref(),
    )
    .await
    .map_err(AppError::Database)?;

    let has_more = rows.len() as i64 > limit;
    let records: Vec<LexiconRecordEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| {
            let uri = format!("at://{}/{}/{}", r.did, r.collection, r.rkey);
            LexiconRecordEntry {
                uri,
                cid: r.cid,
                collection: r.collection,
                value: r.value_json,
                rev: r.rev,
                indexed_at: r.indexed_at.to_rfc3339(),
            }
        })
        .collect();

    let cursor = if has_more {
        records.last().map(|r| {
            r.uri
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string()
        })
    } else {
        None
    };

    Ok(Json(ListLexiconRecordsResponse { records, cursor }))
}

/// Query parameters for countLexiconRecords.
#[derive(Debug, Deserialize)]
pub struct CountLexiconRecordsParams {
    /// DID of the repo owner.
    pub did: String,
    /// Collection prefix (short alias or full namespace).
    pub prefix: String,
}

/// Response for countLexiconRecords.
#[derive(Debug, Serialize)]
pub struct CountLexiconRecordsResponse {
    /// Total count across all matching collections.
    pub count: i64,
    /// Per-collection breakdown.
    pub collections: Vec<CollectionCount>,
}

/// Count for a single collection within the prefix.
#[derive(Debug, Serialize)]
pub struct CollectionCount {
    pub collection: String,
    pub count: i64,
}

/// GET /xrpc/com.bytescape.appview.countLexiconRecords
///
/// Returns the total number of indexed records matching a collection prefix
/// for a DID, with a per-collection breakdown.
pub async fn count_lexicon_records(
    State(state): State<AppState>,
    Query(params): Query<CountLexiconRecordsParams>,
) -> AppResult<Json<CountLexiconRecordsResponse>> {
    let prefix = normalize_prefix(&params.prefix)?;

    let counts = crate::db::pds::PdsIndexedRecordRow::count_by_did_prefix(
        &state.db,
        &params.did,
        &prefix,
    )
    .await
    .map_err(AppError::Database)?;

    let total: i64 = counts.iter().map(|(_, c)| c).sum();
    let collections: Vec<CollectionCount> = counts
        .into_iter()
        .map(|(collection, count)| CollectionCount { collection, count })
        .collect();

    Ok(Json(CountLexiconRecordsResponse {
        count: total,
        collections,
    }))
}

/// Response for listCustomCollections.
#[derive(Debug, Serialize)]
pub struct ListCustomCollectionsResponse {
    pub prefixes: Vec<CustomLexiconPrefix>,
}

#[derive(Debug, Serialize)]
pub struct CustomLexiconPrefix {
    /// Short alias (e.g., "archive", "events").
    pub alias: String,
    /// Full namespace prefix (e.g., "com.bytescape.archive.").
    pub prefix: String,
    /// Human-readable description.
    pub description: String,
}

/// GET /xrpc/com.bytescape.appview.listCustomCollections
///
/// Returns the set of custom lexicon namespace prefixes that Bytescape
/// indexes, along with short aliases for client convenience.
pub async fn list_custom_collections(
    _state: State<AppState>,
) -> Json<ListCustomCollectionsResponse> {
    let prefixes = vec![
        CustomLexiconPrefix {
            alias: "archive".to_string(),
            prefix: "com.bytescape.archive.".to_string(),
            description: "Imported archives (Facebook, Instagram, etc.)".to_string(),
        },
        CustomLexiconPrefix {
            alias: "events".to_string(),
            prefix: "community.lexicon.calendar.".to_string(),
            description: "Events and RSVPs (interoperable with atmo.rsvp, Smoke Signal)".to_string(),
        },
        CustomLexiconPrefix {
            alias: "exchange".to_string(),
            prefix: "com.bytescape.exchange.".to_string(),
            description: "Marketplace listings".to_string(),
        },
        CustomLexiconPrefix {
            alias: "groups".to_string(),
            prefix: "space.bytescape.".to_string(),
            description: "Group spaces, rooms, threads, and messages".to_string(),
        },
    ];

    Json(ListCustomCollectionsResponse { prefixes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_custom_lexicon_collection() {
        assert!(is_custom_lexicon_collection("com.bytescape.archive.post"));
        assert!(is_custom_lexicon_collection("com.bytescape.archive.photo"));
        assert!(is_custom_lexicon_collection("community.lexicon.calendar.event"));
        assert!(is_custom_lexicon_collection("community.lexicon.calendar.rsvp"));
        assert!(is_custom_lexicon_collection("com.bytescape.exchange.listing"));
        assert!(is_custom_lexicon_collection("space.bytescape.space"));
        assert!(is_custom_lexicon_collection("space.bytescape.room"));

        // Standard AT Protocol collections should NOT match
        assert!(!is_custom_lexicon_collection("app.bsky.feed.post"));
        assert!(!is_custom_lexicon_collection("app.bsky.actor.profile"));
        assert!(!is_custom_lexicon_collection("app.bsky.graph.follow"));
    }

    #[test]
    fn test_normalize_prefix_short_aliases() {
        assert_eq!(normalize_prefix("archive").unwrap(), "com.bytescape.archive.");
        assert_eq!(normalize_prefix("vault").unwrap(), "com.bytescape.archive.");
        assert_eq!(normalize_prefix("events").unwrap(), "community.lexicon.calendar.");
        assert_eq!(normalize_prefix("calendar").unwrap(), "community.lexicon.calendar.");
        assert_eq!(normalize_prefix("exchange").unwrap(), "com.bytescape.exchange.");
        assert_eq!(normalize_prefix("marketplace").unwrap(), "com.bytescape.exchange.");
        assert_eq!(normalize_prefix("groups").unwrap(), "space.bytescape.");
        assert_eq!(normalize_prefix("spaces").unwrap(), "space.bytescape.");
    }

    #[test]
    fn test_normalize_prefix_full_namespaces() {
        assert_eq!(
            normalize_prefix("com.bytescape.archive.").unwrap(),
            "com.bytescape.archive."
        );
        assert_eq!(
            normalize_prefix("community.lexicon.calendar.").unwrap(),
            "community.lexicon.calendar."
        );
    }

    #[test]
    fn test_normalize_prefix_rejects_unknown() {
        assert!(normalize_prefix("com.example.unknown").is_err());
        assert!(normalize_prefix("random").is_err());
    }
}
