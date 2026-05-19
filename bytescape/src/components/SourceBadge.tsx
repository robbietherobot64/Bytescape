/**
 * SourceBadge
 *
 * Compact provenance pill for normalized content items.
 * Updated for identity-first architecture (v29) — 5-variant Source enum.
 *
 * Cross-system note:
 * - Source labels map to protocol-level sources: bytescape, activitypub, bluesky, rss, archive
 * - Legacy per-platform strings (mastodon, lemmy, facebook, etc.) are mapped to their protocol
 */

import { getSourceConfig } from '../utils/platform';

/** Props for the exported `SourceBadge` component. */
interface SourceBadgeProps {
    /** Normalized source key (connector/provider identifier). */
    source: string;
    /** Optional domain from content_source for tooltip */
    domain?: string;
}

/**
 * Exported badge component for showing a source key with visual identity.
 */
export function SourceBadge({ source, domain }: SourceBadgeProps) {
    const c = getSourceConfig(source);

    return (
        <span
            className="source-badge"
            style={{ background: c.bg, color: c.color, borderColor: c.border }}
            title={domain ? `${c.label} — ${domain}` : c.label}
        >
            {c.emoji} {c.label}
        </span>
    );
}
