//! AppView module — firehose consumer and derived record index (AD-02).
//!
//! The firehose consumer polls `pds_firehose_seq` for new events and
//! reconciles `pds_indexed_records` with the PDS state. `lexicons` maintains
//! the denormalized custom-lexicon tables (vault/events/marketplace/groups,
//! BYTES-49) and `handle_resolver` owns the DID ↔ handle cache. The query
//! surface exposes collection-scoped record listing for downstream lexicon
//! queries.

pub mod firehose_consumer;
pub mod handle_resolver;
pub mod lexicons;
pub mod lexicon_index;
pub mod record_query;
