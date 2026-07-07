//! Postgres-backed RepoStorage implementation for rsky-repo.
//! (Placeholder — not implemented in this spike. Using MemoryBlockstore for now.)

// TODO: Implement SqlxPostgresStorage that implements rsky_repo::storage::types::RepoStorage
// against our sqlx PgPool. This would persist IPLD blocks to a `pds_ipld_blocks` table
// and track repo roots in a `pds_repo_roots` table.