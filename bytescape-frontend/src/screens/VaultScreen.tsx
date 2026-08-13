/**
 * VaultScreen — archive browser for imported content (spec: Vault, FR-5).
 *
 * Reads GET /api/vault (the `archive_posts` AppView index), filters by source
 * platform, content type, and date range. Renders imported posts chronologically
 * with a media lightbox.
 *
 * Imported posts are stored as `com.bytescape.archive.post` records — they
 * appear on Bytescape but are NOT delivered to followers' feeds (FR-5).
 */
import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { fetchVault, blobUrl, type VaultPost } from "../lib/import-api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";

const PLATFORMS = [
  { id: "all", label: "All Platforms" },
  { id: "facebook", label: "Facebook" },
  { id: "instagram", label: "Instagram" },
  { id: "threads", label: "Threads" },
];

const CONTENT_TYPES = [
  { id: "all", label: "All Types" },
  { id: "text", label: "Text" },
  { id: "image", label: "Images" },
  { id: "video", label: "Video" },
];

const DATE_PRESETS = [
  { id: "all", label: "All Time" },
  { id: "month", label: "Last Month" },
  { id: "year", label: "Last Year" },
  { id: "custom", label: "Custom…" },
];

export function VaultScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [posts, setPosts] = useState<VaultPost[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [platform, setPlatform] = useState<string>("all");
  const [contentType, setContentType] = useState<string>("all");
  const [datePreset, setDatePreset] = useState<string>("all");
  const [dateFrom, setDateFrom] = useState<string>("");
  const [dateTo, setDateTo] = useState<string>("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [lightbox, setLightbox] = useState<{ cid: string; text?: string | null } | null>(null);
  const [activeFilterCount, setActiveFilterCount] = useState(0);

  const computeDateRange = useCallback((): { from?: string; to?: string } => {
    const now = new Date();
    switch (datePreset) {
      case "month": {
        const from = new Date(now);
        from.setMonth(from.getMonth() - 1);
        return { from: from.toISOString().slice(0, 10) };
      }
      case "year": {
        const from = new Date(now);
        from.setFullYear(from.getFullYear() - 1);
        return { from: from.toISOString().slice(0, 10) };
      }
      case "custom":
        return {
          from: dateFrom || undefined,
          to: dateTo || undefined,
        };
      default:
        return {};
    }
  }, [datePreset, dateFrom, dateTo]);

  const load = useCallback(
    async (c?: string | null) => {
      setLoading(true);
      setError(null);
      try {
        const { from, to } = computeDateRange();
        const res = await fetchVault({
          platform: platform === "all" ? undefined : platform,
          content_type: contentType === "all" ? undefined : contentType,
          date_from: from,
          date_to: to,
          cursor: c ?? undefined,
        });
        setPosts((prev) => (c ? [...prev, ...res.posts] : res.posts));
        setCursor(res.cursor ?? null);
      } catch (e) {
        setError((e as Error).message || "Failed to load the vault.");
      } finally {
        setLoading(false);
      }
    },
    [platform, contentType, computeDateRange]
  );

  // Reload when filters change (not cursor).
  useEffect(() => {
    load();
  }, [load]);

  // Track active filter count.
  useEffect(() => {
    let count = 0;
    if (platform !== "all") count++;
    if (contentType !== "all") count++;
    if (datePreset !== "all") count++;
    setActiveFilterCount(count);
  }, [platform, contentType, datePreset]);

  const clearFilters = () => {
    setPlatform("all");
    setContentType("all");
    setDatePreset("all");
    setDateFrom("");
    setDateTo("");
  };

  const formatDate = (iso?: string | null) => {
    if (!iso) return "";
    const d = new Date(iso);
    return isNaN(d.getTime())
      ? iso
      : d.toLocaleDateString(undefined, {
          year: "numeric",
          month: "short",
          day: "numeric",
        });
  };

  const platformLabel = (p: string) =>
    PLATFORMS.find((pl) => pl.id === p)?.label ?? p;

  return (
    <div className="vault-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="vault-shell">
        <header className="vault-header">
          <div>
            <h1>📦 Vault</h1>
            <p className="vault-sub">
              Your imported archive — Facebook, Instagram, Threads. Posts here
              are never delivered to followers' feeds.
            </p>
          </div>
          <div className="vault-header-actions">
            <button
              className="import-cta"
              onClick={() => navigate("/social-graph")}
            >
              🔍 Find Friends
            </button>
            <button
              className="import-cta primary"
              onClick={() => navigate("/import")}
            >
              📥 New Import
            </button>
          </div>
        </header>

        {/* Filter bar */}
        <div className="vault-filter-bar">
          {/* Platform filter */}
          <div className="vault-filter-group">
            <label className="vault-filter-label">Source</label>
            <div className="vault-filters">
              {PLATFORMS.map((p) => (
                <button
                  key={p.id}
                  className={`vault-filter${platform === p.id ? " active" : ""}`}
                  onClick={() => setPlatform(p.id)}
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>

          {/* Content type filter */}
          <div className="vault-filter-group">
            <label className="vault-filter-label">Type</label>
            <div className="vault-filters">
              {CONTENT_TYPES.map((ct) => (
                <button
                  key={ct.id}
                  className={`vault-filter${contentType === ct.id ? " active" : ""}`}
                  onClick={() => setContentType(ct.id)}
                >
                  {ct.label}
                </button>
              ))}
            </div>
          </div>

          {/* Date range filter */}
          <div className="vault-filter-group">
            <label className="vault-filter-label">Date</label>
            <div className="vault-filters">
              {DATE_PRESETS.map((dp) => (
                <button
                  key={dp.id}
                  className={`vault-filter${datePreset === dp.id ? " active" : ""}`}
                  onClick={() => setDatePreset(dp.id)}
                >
                  {dp.label}
                </button>
              ))}
            </div>
          </div>

          {/* Custom date range inputs */}
          {datePreset === "custom" && (
            <div className="vault-date-range">
              <label className="vault-date-label">
                From
                <input
                  type="date"
                  className="vault-date-input"
                  value={dateFrom}
                  onChange={(e) => setDateFrom(e.target.value)}
                />
              </label>
              <label className="vault-date-label">
                To
                <input
                  type="date"
                  className="vault-date-input"
                  value={dateTo}
                  onChange={(e) => setDateTo(e.target.value)}
                />
              </label>
            </div>
          )}

          {/* Active filter chips */}
          {activeFilterCount > 0 && (
            <div className="vault-active-filters">
              {platform !== "all" && (
                <span className="vault-chip">
                  #{platformLabel(platform)}{" "}
                  <button onClick={() => setPlatform("all")}>✕</button>
                </span>
              )}
              {contentType !== "all" && (
                <span className="vault-chip">
                  #{CONTENT_TYPES.find((ct) => ct.id === contentType)?.label}{" "}
                  <button onClick={() => setContentType("all")}>✕</button>
                </span>
              )}
              {datePreset !== "all" && (
                <span className="vault-chip">
                  #{DATE_PRESETS.find((dp) => dp.id === datePreset)?.label}{" "}
                  <button onClick={() => setDatePreset("all")}>✕</button>
                </span>
              )}
              <button className="vault-clear-all" onClick={clearFilters}>
                Clear all
              </button>
            </div>
          )}
        </div>

        {error && <p className="import-error-text">⚠ {error}</p>}

        {/* Empty state */}
        {!loading && posts.length === 0 && (
          <div className="vault-empty">
            <p>
              {activeFilterCount > 0
                ? "No posts match your filters."
                : "Nothing here yet."}
            </p>
            <p className="vault-empty-sub">
              {activeFilterCount > 0
                ? "Try adjusting your filters or clearing them."
                : "Import a Facebook, Instagram, or Threads archive to populate your vault."}
            </p>
            {activeFilterCount > 0 ? (
              <button className="import-cta" onClick={clearFilters}>
                Clear filters
              </button>
            ) : (
              <button
                className="import-cta primary"
                onClick={() => navigate("/import")}
              >
                Start an import
              </button>
            )}
          </div>
        )}

        {/* Post grid */}
        <div className="vault-grid">
          {posts.map((post) => (
            <article key={post.uri} className="vault-card">
              <div className="vault-card-meta">
                <span className={`vault-badge ${post.source_platform}`}>
                  📦 {post.source_platform}
                </span>
                <span className="vault-date">{formatDate(post.original_ts)}</span>
              </div>
              {post.content_text && (
                <p className="vault-card-text">{post.content_text}</p>
              )}
              {post.media.length > 0 && (
                <div
                  className={`vault-thumbs${post.media.length > 1 ? " multi" : ""}`}
                >
                  {post.media.slice(0, 4).map((cid) => (
                    <button
                      key={cid}
                      className="vault-thumb"
                      onClick={() =>
                        setLightbox({ cid, text: post.content_text })
                      }
                    >
                      <img
                        src={blobUrl(cid)}
                        alt="Imported media"
                        loading="lazy"
                      />
                    </button>
                  ))}
                  {post.media.length > 4 && (
                    <span className="vault-thumb-more">
                      +{post.media.length - 4}
                    </span>
                  )}
                </div>
              )}
              <div className="vault-card-actions">
                <button
                  className="vault-share-btn"
                  title="Copy share link"
                  onClick={() => {
                    const url = `${window.location.origin}/vault#post-${encodeURIComponent(post.uri)}`;
                    navigator.clipboard.writeText(url);
                    window.dispatchEvent(
                      new CustomEvent("bytescape:toast", {
                        detail: { message: "Link copied!", kind: "success" },
                      })
                    );
                  }}
                >
                  🔗 Share
                </button>
              </div>
            </article>
          ))}
        </div>

        {loading && <div className="skeleton vault-skeleton" />}
        {cursor && !loading && (
          <button className="vault-load-more" onClick={() => load(cursor)}>
            &gt; Load more
          </button>
        )}
      </div>
      <MobileNav />

      {/* Lightbox */}
      {lightbox && (
        <div
          className="vault-lightbox"
          onClick={() => setLightbox(null)}
          role="dialog"
          aria-modal="true"
          aria-label="Media viewer"
        >
          <img src={blobUrl(lightbox.cid)} alt="Imported media" />
          {lightbox.text && <p>{lightbox.text}</p>}
          <button
            className="vault-lightbox-close"
            onClick={() => setLightbox(null)}
            aria-label="Close"
          >
            ✕
          </button>
        </div>
      )}
    </div>
  );
}
