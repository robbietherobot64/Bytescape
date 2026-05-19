//! # connectors/mod.rs — Platform Connector Registry
//!
//! This module defines the `Source` enum and re-exports all platform connectors.
//! Each connector knows how to fetch or parse data from one social media platform
//! and normalize it into Bytescape's universal `BytescapeItem` format.
//!
//! ## Connector Types
//! - **Live connectors** (Bluesky): Pull data in real-time via API calls.
//!   Require the user to authenticate with their platform credentials.
//! - **Archive connectors** (Facebook, Instagram): Parse offline data exports (ZIP files)
//!   that the user has downloaded from the platform's "Download Your Data" feature.
//! - **ActivityPub reader** (activitypub/): Unified reader for ANY fediverse server
//!   (Mastodon, Lemmy, PieFed, mbin, Pixelfed, PeerTube). No per-connector needed.
//!
//! ## Related Files
//! - `models/mod.rs` — The `BytescapeItem` type that all connectors produce
//! - `commands/import.rs` — The import pipeline that calls archive connectors
//! - `commands/feed_aggregation.rs` — The feed pipeline that calls live connectors

pub mod bluesky;
pub mod facebook;
pub mod instagram;

// Archived connectors — preserved for migration import only (B29-6)
// These are no longer used for live feed fetching. The unified AP reader
// in `activitypub/reader.rs` handles all fediverse content.
pub mod archived;

use serde::{Deserialize, Serialize};

/// Every platform connector normalizes data into BytescapeItem.
/// This enum identifies which protocol a piece of content came from.
/// Used for source badges in the UI, for routing API calls, and for tracking data provenance.
///
/// Consolidated from 11 variants to 5 in Sprint v29 (identity-first architecture).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Source {
    /// Locally created in Bytescape, published via our AP actor
    Bytescape,
    /// ANY fediverse server (Mastodon, Lemmy, Pixelfed, PeerTube, mbin, PieFed, etc.)
    ActivityPub,
    /// Bluesky (AT Protocol) — separate protocol, linked account
    Bluesky,
    /// RSS/Atom syndicated feeds
    Rss,
    /// Non-federated archive imports (Facebook, Instagram, Google Takeout, Twitter/X)
    Archive,
}

impl Source {
    /// Returns the lowercase string identifier used in database storage and IPC.
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::Bytescape => "bytescape",
            Source::ActivityPub => "activitypub",
            Source::Bluesky => "bluesky",
            Source::Rss => "rss",
            Source::Archive => "archive",
        }
    }

    /// Parses a source string back into a Source enum.
    /// Maps legacy platform names to their consolidated protocol:
    /// - mastodon, lemmy, mbin, piefed → ActivityPub
    /// - facebook, instagram, google, twitter → Archive
    pub fn from_name(s: &str) -> Self {
        match s {
            "bytescape" | "manual" => Source::Bytescape,
            "activitypub" | "mastodon" | "lemmy" | "mbin" | "piefed" => Source::ActivityPub,
            "bluesky" => Source::Bluesky,
            "rss" => Source::Rss,
            "archive" | "facebook" | "instagram" | "google" | "twitter" => Source::Archive,
            _ => Source::Bytescape,
        }
    }

    /// Human-readable display name for the source (shown in UI).
    pub fn label(&self) -> &'static str {
        match self {
            Source::Bytescape => "Bytescape",
            Source::ActivityPub => "ActivityPub",
            Source::Bluesky => "Bluesky",
            Source::Rss => "RSS",
            Source::Archive => "Archives",
        }
    }

    /// Emoji icon for the source (shown in source badges and UI labels).
    pub fn emoji(&self) -> &'static str {
        match self {
            Source::Bytescape => "✨",
            Source::ActivityPub => "🌐",
            Source::Bluesky => "🦋",
            Source::Rss => "📡",
            Source::Archive => "📦",
        }
    }
}
