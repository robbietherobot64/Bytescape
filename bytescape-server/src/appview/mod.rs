//! AppView module — firehose consumer and derived record index (AD-02).
//!
//! The firehose consumer polls `pds_firehose_seq` for new events and
//! reconciles `pds_indexed_records` with the PDS state. The query surface
//! exposes collection-scoped record listing for downstream lexicon queries.

pub mod firehose_consumer;
pub mod record_query;
