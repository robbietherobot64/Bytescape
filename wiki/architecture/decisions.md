# Architecture Decisions

These decisions were made before writing any code. They guide all implementation choices.

---

## AD-01: PDS-First Write Model

**Status:** Accepted
**Date:** 2026-08-03

### Decision

All natively-authored content (posts, follows, likes, profile data) writes to the user's PDS repo first via a signed MST commit. Postgres is a **derived index** populated by the firehose consumer.

### How it works

```
User creates a post
  → API handler loads user's PDS repo
  → Writes app.bsky.feed.post record to repo (signed commit)
  → Commit emits firehose event (pds_firehose_seq + pg_notify)
  → Firehose consumer processes event, upserts into pds_indexed_records
  → Handler also does a direct index insert (fast-path for read-after-write)
  → Returns to client with URI + CID
```

### Why PDS-first?

- **Data sovereignty:** The user's canonical content is in their PDS repo, not our database. They can export it, move it to another PDS provider, and verify its integrity.
- **Federation correctness:** The firehose is the protocol's source of truth. If our Postgres index is lost, we rebuild from firehose replay — no dual-write windows, no backfill sprints.
- **AT Protocol alignment:** This is how AT Protocol is designed to work. Fighting it creates edge cases.

### What about imported content?

Imported content (Facebook/Instagram/Threads archives) is **AppView-only** — it never goes into the PDS repo. These are mirrors of content authored elsewhere, not the user's canonical records. They live only in Postgres.

### Read-after-write consistency

After a PDS write, the handler does a **direct insert into `pds_indexed_records`** as a fast-path. This ensures the client can read the record immediately without waiting for the firehose consumer (which has a ~100ms poll interval). The firehose consumer will eventually reconcile the index with the PDS state.

---

## AD-02: Single Binary, Clear Module Boundaries

**Status:** Accepted

### Decision

One Axum binary with clear internal module separation:

```
bytescape-server/src/
├── main.rs              # Bootstrap, route mounting
├── config.rs            # AppConfig from env vars
├── error.rs             # AppError enum
├── state.rs             # AppState (shared across handlers)
├── pds/                 # PDS core (the source of truth)
│   ├── mod.rs           # XRPC endpoints
│   ├── account.rs       # Account creation, key management
│   ├── storage.rs       # SqlxPostgresStorage (RepoStorage impl)
│   ├── did_doc.rs       # DID document hosting
│   ├── firehose_emit.rs # Commit → firehose event
│   └── firehose_consumer.rs # Firehose → Postgres index
├── appview/             # Derived index + query APIs
│   ├── consumer.rs      # Relay firehose consumer
│   ├── endpoints.rs     # AppView XRPC endpoints
│   └── handle_resolver.rs # DID → handle cache
├── api/                 # REST API for frontend
│   ├── mod.rs           # Route registration
│   ├── auth.rs          # Signup, login, refresh, email verify
│   ├── profile.rs       # Profile CRUD, widgets, wall
│   ├── feed/            # Feed aggregation (multiple files)
│   ├── import.rs        # Archive import
│   ├── posts.rs         # Post create/delete
│   ├── events.rs        # Events, RSVP
│   ├── forums.rs        # Forums
│   ├── exchange.rs      # Marketplace
│   └── ...              # Other features
├── auth/                # Auth primitives
│   ├── jwt.rs           # JWT create/validate
│   ├── password.rs      # Argon2 hash/verify
│   ├── refresh_token.rs # Token family rotation
│   └── email_verification.rs
├── db/                  # Database access layer
│   ├── mod.rs           # Pool, migrations
│   ├── users.rs         # UserRow
│   ├── posts.rs         # PostRow
│   └── ...              # One file per table
├── oauth/               # OAuth clients (outbound)
│   ├── bluesky.rs       # Bluesky OAuth + API client
│   └── mastodon.rs      # Mastodon OAuth + API client
└── oauth_server/        # ATProto OAuth server (inbound)
    └── mod.rs           # PAR, authorize, token endpoints
```

### Dependency rules

- `api/` can call `pds/`, `db/`, `auth/`, `oauth/`
- `pds/` can call `db/`
- `appview/` can call `db/`
- `auth/` is standalone (no dependencies on other modules)
- `db/` is standalone (only depends on sqlx)
- No circular dependencies.

---

## AD-03: did:web Only (for now)

**Status:** Accepted

### Decision

Use `did:web:{handle}.{domain}` exclusively. No `did:plc` support.

### Why

- `did:web` maps directly to HTTP: `did:web:alice.bytescape.social` resolves at `https://alice.bytescape.social/.well-known/did.json`
- No external dependency (PLC directory)
- Simple to implement and debug
- `did:plc` deferred to post-1.0 (requires PLC directory registration and update signing)

---

## AD-04: Error Handling

**Status:** Accepted

### Decision

Single `AppError` enum with `thiserror`. All handlers return `Result<Json<T>, AppError>`.

### Variants

| Variant | HTTP Status | When to use |
|---------|-------------|-------------|
| `Auth(String)` | 401 | Invalid credentials, expired token |
| `NotFound(String)` | 404 | Resource doesn't exist |
| `BadRequest(String)` | 400 | Validation failure, bad input |
| `Conflict(String)` | 409 | Duplicate resource |
| `Forbidden(String)` | 403 | Insufficient permissions |
| `Database(sqlx::Error)` | 500 | DB errors (logged, generic message returned) |
| `OAuth(String)` | 400/401/502 | OAuth-specific errors |
| `Internal(String)` | 500 | Unexpected errors (logged) |

---

## AD-05: Testing Strategy

**Status:** Accepted

### Decision

- **Unit tests** in each module (`#[cfg(test)]` blocks) for pure logic
- **Integration tests** in `tests/` directory requiring a running Postgres
- **Target:** Every public function in `db/`, `auth/`, `pds/` has at least one test
- **Frontend:** Vitest + React Testing Library for component tests

### Test database

Integration tests use a dedicated test database (`bytescape_test`). Tests create and tear down their own data. No shared state between tests.

---

## AD-06: Dependency Choices

**Status:** Accepted

### Keep from old codebase

| Crate | Purpose |
|-------|---------|
| axum 0.8 | Web framework |
| tokio | Async runtime |
| sqlx 0.8 | Database (Postgres) |
| serde/serde_json | Serialization |
| jsonwebtoken | JWT |
| argon2 | Password hashing |
| secp256k1 | PDS repo signing |
| ed25519-dalek | DPoP proof signing |
| reqwest | HTTP client |
| chrono | Time handling |
| uuid | ID generation |
| tracing | Logging |
| zip | Archive extraction |
| scraper | HTML parsing (imports) |
| rss/atom_syndication | RSS feed parsing |
| lettre | Email sending |
| aws-sdk-s3 | S3 storage |
| regex | Pattern matching |
| image | Image processing |
| base64/multibase | Encoding |

### Drop

| Crate | Reason |
|-------|--------|
| sea-orm | Never used — all DB access via sqlx |
| atrium-rs | Never imported — used direct reqwest calls instead |

### Add

| Crate | Purpose |
|-------|--------|
| tower-http | CORS, compression, tracing middleware |
| testcontainers | Integration test database setup |
