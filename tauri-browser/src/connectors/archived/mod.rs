//! # Archived Connectors — Migration Import Only (B29-6)
//!
//! These connectors were decommissioned as live feed sources in Sprint v29.
//! They are preserved here solely for the migration import flow — when a user
//! imports their post history and following list from a previous platform.
//!
//! Do NOT use these for live feed fetching. The unified AP reader in
//! `activitypub/reader.rs` handles all fediverse content.
//!
//! ## Retained Functions
//! - `mastodon.rs`: `fetch_user_posts`, `get_following_list`, `normalize_instance`
//! - `lemmy.rs`: `fetch_user_posts`, `get_subscribed_communities`
//! - `mbin.rs`: (minimal — public outbox reading only)
//! - `piefed.rs`: (minimal — public outbox reading only)

pub mod mastodon;
pub mod lemmy;
pub mod mbin;
pub mod piefed;
