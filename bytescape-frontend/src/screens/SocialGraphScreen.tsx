/**
 * SocialGraphScreen — Friend discovery from imported archives (spec: FR-4).
 *
 * Mutual import matching (primary), handle/name matching (fallback),
 * confidence scoring (high/medium/low), one-click follow all/individual.
 */
import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  discoverContacts,
  followContacts,
  type SuggestedFollow,
} from "../lib/social-graph-api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";

const CONFIDENCE_META: Record<string, { icon: string; label: string; color: string }> = {
  high: { icon: "🟢", label: "High confidence", color: "var(--accent)" },
  medium: { icon: "🟡", label: "Medium confidence", color: "#e6a817" },
  low: { icon: "🔴", label: "Low confidence", color: "var(--text-muted)" },
};
const DEFAULT_CONF = { icon: "⚪", label: "Unknown", color: "var(--text-muted)" };

const ACCOUNT_BADGES: Record<string, { icon: string; label: string }> = {
  bytescape: { icon: "📦", label: "Bytescape" },
  bluesky: { icon: "🦋", label: "Bluesky" },
};

export function SocialGraphScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [suggestions, setSuggestions] = useState<SuggestedFollow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [following, setFollowing] = useState<Set<string>>(new Set());
  const [followAllBusy, setFollowAllBusy] = useState(false);
  const [followAllDone, setFollowAllDone] = useState(false);
  const [minConfidence, setMinConfidence] = useState<string>("medium");
  const [selected, setSelected] = useState<Set<string>>(new Set());

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await discoverContacts();
      setSuggestions(res.suggestions);
    } catch (e) {
      setError((e as Error).message || "Failed to discover contacts.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleFollowOne = async (did: string) => {
    setFollowing((prev) => new Set(prev).add(did));
    try {
      await followContacts({ did });
      setSuggestions((prev) =>
        prev.map((s) => (s.did === did ? { ...s, already_following: true } : s))
      );
    } catch {
      setFollowing((prev) => {
        const next = new Set(prev);
        next.delete(did);
        return next;
      });
    }
  };

  const handleFollowAll = async () => {
    setFollowAllBusy(true);
    try {
      await followContacts({ follow_all: true, min_confidence: minConfidence });
      setSuggestions((prev) =>
        prev.map((s) =>
          s.confidence === "high" ||
          (s.confidence === "medium" && minConfidence !== "high") ||
          minConfidence === "low"
            ? { ...s, already_following: true }
            : s
        )
      );
      setFollowAllDone(true);
    } catch (e) {
      setError((e as Error).message || "Failed to follow all.");
    } finally {
      setFollowAllBusy(false);
    }
  };

  const handleFollowSelected = async () => {
    const toFollow = [...selected].filter(
      (did) => !suggestions.find((s) => s.did === did)?.already_following
    );
    if (toFollow.length === 0) return;
    setFollowAllBusy(true);
    try {
      for (const did of toFollow) {
        await followContacts({ did });
        setSuggestions((prev) =>
          prev.map((s) => (s.did === did ? { ...s, already_following: true } : s))
        );
      }
      setSelected(new Set());
    } catch (e) {
      setError((e as Error).message || "Failed to follow selected.");
    } finally {
      setFollowAllBusy(false);
    }
  };

  const toggleSelect = (did: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(did)) next.delete(did);
      else next.add(did);
      return next;
    });
  };

  const toggleSelectAll = () => {
    const visible = filteredSuggestions.filter((s) => !s.already_following);
    if (selected.size === visible.length) {
      setSelected(new Set());
    } else {
      setSelected(new Set(visible.map((s) => s.did)));
    }
  };

  // Filter by minimum confidence level.
  const confidenceOrder = { high: 3, medium: 2, low: 1 };
  const minLevel = confidenceOrder[minConfidence as keyof typeof confidenceOrder] ?? 2;
  const filteredSuggestions = suggestions.filter(
    (s) =>
      (confidenceOrder[s.confidence as keyof typeof confidenceOrder] ?? 0) >= minLevel
  );

  const highCount = suggestions.filter((s) => s.confidence === "high").length;
  const mediumCount = suggestions.filter((s) => s.confidence === "medium").length;
  const lowCount = suggestions.filter((s) => s.confidence === "low").length;
  const unfollowedCount = filteredSuggestions.filter((s) => !s.already_following).length;

  return (
    <div className="social-graph-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="sg-shell">
        <header className="sg-header">
          <div>
            <h1>🔍 Find Friends</h1>
            <p className="sg-sub">
              People from your imported archives who are already on Bytescape or Bluesky.
            </p>
          </div>
          <div className="sg-header-actions">
            <button
              className="import-cta"
              onClick={() => navigate("/vault")}
            >
              📦 Vault
            </button>
            <button
              className="import-cta"
              onClick={() => navigate("/import")}
            >
              📥 Import
            </button>
          </div>
        </header>

        {/* Confidence filter */}
        <div className="sg-confidence-bar">
          <span className="sg-confidence-label">Show matches:</span>
          {(["high", "medium", "low"] as const).map((level) => {
            const meta = CONFIDENCE_META[level] ?? DEFAULT_CONF;
            const count = level === "high" ? highCount : level === "medium" ? mediumCount : lowCount;
            return (
              <button
                key={level}
                className={`sg-confidence-btn${minConfidence === level ? " active" : ""}`}
                style={{ "--conf-color": meta.color } as React.CSSProperties}
                onClick={() => setMinConfidence(level)}
              >
                {meta.icon} {meta.label} ({count})
              </button>
            );
          })}
        </div>

        {error && <p className="import-error-text">⚠ {error}</p>}

        {/* Stats + bulk actions */}
        {!loading && suggestions.length > 0 && (
          <div className="sg-stats">
            <span className="sg-stats-count">
              {filteredSuggestions.length} matches found
              {unfollowedCount > 0 && ` · ${unfollowedCount} not followed`}
            </span>
            <div className="sg-stats-actions">
              {unfollowedCount > 0 && (
                <>
                  <button
                    className="sg-select-toggle"
                    onClick={toggleSelectAll}
                  >
                    {selected.size === unfollowedCount ? "☑ Deselect all" : "☐ Select all"}
                  </button>
                  {selected.size > 0 && (
                    <button
                      className="import-cta primary"
                      onClick={handleFollowSelected}
                      disabled={followAllBusy}
                    >
                      Follow selected ({selected.size})
                    </button>
                  )}
                  <button
                    className="import-cta primary"
                    onClick={handleFollowAll}
                    disabled={followAllBusy || followAllDone}
                  >
                    {followAllBusy ? "Following…" : followAllDone ? "✓ All followed" : `Follow all (${unfollowedCount})`}
                  </button>
                </>
              )}
            </div>
          </div>
        )}

        {/* Loading skeleton */}
        {loading && (
          <div className="sg-list">
            {Array.from({ length: 5 }).map((_, i) => (
              <div key={i} className="sg-card skeleton" style={{ height: 72 }} />
            ))}
          </div>
        )}

        {/* Empty state */}
        {!loading && suggestions.length === 0 && (
          <div className="sg-empty">
            <div className="sg-empty-icon">🔍</div>
            <h2>No matches found yet</h2>
            <p className="sg-empty-desc">
              Import an archive first so we can find your friends. We match
              contacts from your archive against existing Bytescape and Bluesky
              users.
            </p>
            <button
              className="import-cta primary"
              onClick={() => navigate("/import")}
            >
              📥 Import your archive
            </button>
          </div>
        )}

        {/* Suggestion list */}
        {!loading && filteredSuggestions.length > 0 && (
          <div className="sg-list">
            {/* High confidence section */}
            {filteredSuggestions.some((s) => s.confidence === "high") && (
              <>
                <div className="sg-section-header">
                  🟢 Mutual archive contacts ({filteredSuggestions.filter((s) => s.confidence === "high").length})
                </div>
                {filteredSuggestions
                  .filter((s) => s.confidence === "high")
                  .map((s) => (
                    <SuggestionCard
                      key={s.did}
                      suggestion={s}
                      selected={selected.has(s.did)}
                      following={following.has(s.did)}
                      onFollow={handleFollowOne}
                      onToggleSelect={toggleSelect}
                    />
                  ))}
              </>
            )}

            {/* Medium confidence section */}
            {filteredSuggestions.some((s) => s.confidence === "medium") && (
              <>
                <div className="sg-section-header">
                  🟡 Handle matches ({filteredSuggestions.filter((s) => s.confidence === "medium").length})
                </div>
                {filteredSuggestions
                  .filter((s) => s.confidence === "medium")
                  .map((s) => (
                    <SuggestionCard
                      key={s.did}
                      suggestion={s}
                      selected={selected.has(s.did)}
                      following={following.has(s.did)}
                      onFollow={handleFollowOne}
                      onToggleSelect={toggleSelect}
                    />
                  ))}
              </>
            )}

            {/* Low confidence section */}
            {filteredSuggestions.some((s) => s.confidence === "low") && (
              <>
                <div className="sg-section-header">
                  🔴 Name similarities ({filteredSuggestions.filter((s) => s.confidence === "low").length})
                </div>
                {filteredSuggestions
                  .filter((s) => s.confidence === "low")
                  .map((s) => (
                    <SuggestionCard
                      key={s.did}
                      suggestion={s}
                      selected={selected.has(s.did)}
                      following={following.has(s.did)}
                      onFollow={handleFollowOne}
                      onToggleSelect={toggleSelect}
                    />
                  ))}
              </>
            )}
          </div>
        )}
      </div>
      <MobileNav />
    </div>
  );
}

// ── Suggestion card ──────────────────────────────────────────────────

function SuggestionCard({
  suggestion: s,
  selected,
  following: busy,
  onFollow,
  onToggleSelect,
}: {
  suggestion: SuggestedFollow;
  selected: boolean;
  following: boolean;
  onFollow: (did: string) => void;
  onToggleSelect: (did: string) => void;
}) {
  const conf = CONFIDENCE_META[s.confidence] ?? DEFAULT_CONF;
  const acct = (s.account_type && ACCOUNT_BADGES[s.account_type]) || null;

  return (
    <div className={`sg-card${selected ? " selected" : ""}`}>
      <input
        type="checkbox"
        className="sg-card-checkbox"
        checked={selected}
        onChange={() => onToggleSelect(s.did)}
        disabled={s.already_following}
        aria-label={`Select @${s.handle}`}
      />
      <div className="sg-card-avatar">
        {s.avatar_url ? (
          <img src={s.avatar_url} alt="" />
        ) : (
          <span className="avatar-fallback">{s.handle[0]?.toUpperCase()}</span>
        )}
      </div>
      <div className="sg-card-info">
        <div className="sg-card-name-row">
          <span className="sg-card-handle">@{s.handle}</span>
          {s.display_name && (
            <span className="sg-card-display">{s.display_name}</span>
          )}
          {acct && (
            <span className="sg-card-badge" title={acct.label}>
              {acct.icon}
            </span>
          )}
          <span
            className="sg-card-confidence"
            style={{ color: conf.color }}
            title={s.reason}
          >
            {conf.icon}
          </span>
        </div>
        <p className="sg-card-reason">{s.reason}</p>
        {s.source_platforms.length > 0 && (
          <div className="sg-card-platforms">
            {s.source_platforms.map((p) => (
              <span key={p} className="sg-card-platform">
                {p}
              </span>
            ))}
          </div>
        )}
      </div>
      <div className="sg-card-action">
        {s.already_following ? (
          <span className="sg-card-following">✓ Following</span>
        ) : (
          <button
            className="sg-card-follow-btn"
            onClick={() => onFollow(s.did)}
            disabled={busy}
          >
            {busy ? "…" : "+ Follow"}
          </button>
        )}
      </div>
    </div>
  );
}
