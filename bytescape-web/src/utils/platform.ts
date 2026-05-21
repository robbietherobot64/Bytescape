/**
 * Platform abbreviation convention for the identity-first architecture (v29).
 *
 * Maps the 5-variant Source enum to display properties.
 * Includes backward compatibility for old per-platform source strings.
 */

import type { Source } from '../types';

type SourceConfig = { abbrev: string; emoji: string; label: string; bg: string; color: string; border: string };

const SOURCE_MAP: Record<string, SourceConfig> = {
    bytescape:   { abbrev: 'Byt',  emoji: '✨', label: 'Bytescape', bg: 'rgba(168,85,247,0.15)', color: '#a855f7', border: 'rgba(168,85,247,0.3)' },
    activitypub: { abbrev: 'AP',   emoji: '🌐', label: 'Fediverse', bg: 'rgba(16,185,129,0.15)', color: '#34d399', border: 'rgba(16,185,129,0.3)' },
    bluesky:     { abbrev: 'Bsk',  emoji: '🦋', label: 'Bluesky',   bg: 'rgba(59,130,246,0.15)', color: '#60a5fa', border: 'rgba(59,130,246,0.3)' },
    rss:         { abbrev: 'RSS',  emoji: '📡', label: 'RSS',       bg: 'rgba(245,158,11,0.15)', color: '#f59e0b', border: 'rgba(245,158,11,0.3)' },
    archive:     { abbrev: 'Arch', emoji: '📦', label: 'Archive',   bg: 'rgba(136,136,168,0.15)', color: 'var(--text-muted)', border: 'var(--border)' },
};

/** Old per-platform sources that map to activitypub */
const AP_LEGACY = new Set(['mastodon', 'lemmy', 'mbin', 'piefed', 'pixelfed', 'peertube']);
/** Old per-platform sources that map to archive */
const ARCHIVE_LEGACY = new Set(['facebook', 'instagram', 'google', 'twitter']);

/**
 * Returns the display config for a source key.
 * Falls back to activitypub or archive for legacy platform strings.
 */
export function getSourceConfig(source: string): SourceConfig {
    const key = source.toLowerCase();
    if (SOURCE_MAP[key]) return SOURCE_MAP[key];
    if (AP_LEGACY.has(key)) return SOURCE_MAP.activitypub;
    if (ARCHIVE_LEGACY.has(key)) return SOURCE_MAP.archive;
    return { abbrev: key.slice(0, 3), emoji: '📝', label: source, bg: 'rgba(136,136,168,0.15)', color: 'var(--text-muted)', border: 'var(--border)' };
}

/**
 * Returns the vowel-less abbreviation for a platform name.
 * Falls back to the raw lowercase key if not in the map.
 */
export function platformAbbrev(source: string): string {
    return getSourceConfig(source).abbrev;
}

/**
 * Returns the emoji for a platform source key.
 */
export function platformEmoji(source: string): string {
    return getSourceConfig(source).emoji;
}

/**
 * Returns the display label for a platform source key.
 */
export function platformLabel(source: string): string {
    return getSourceConfig(source).label;
}

/**
 * Check if a source string is a valid new Source enum value.
 */
export function isValidSource(source: string): source is Source {
    return source.toLowerCase() in SOURCE_MAP;
}

/**
 * Normalize a legacy source string to the new 5-variant Source enum.
 */
export function normalizeSource(source: string): Source {
    const key = source.toLowerCase();
    if (key in SOURCE_MAP) return key as Source;
    if (AP_LEGACY.has(key)) return 'activitypub';
    if (ARCHIVE_LEGACY.has(key)) return 'archive';
    return 'bytescape';
}
