/**
 * VaultScreen — archive browser for imported content (spec: Vault, FR-5).
 *
 * Reads GET /api/vault (the `archive_posts` AppView index), filters by source
 * platform, and renders imported posts chronologically with a media lightbox.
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

export function VaultScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [posts, setPosts] = useState<VaultPost[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [platform, setPlatform] = useState<string>("all");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [lightbox, setLightbox] = useState<{ cid: string; text?: string | null } | null>(null);

  const load = useCallback(async (p: string, c?: string | null) => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetchVault({ platform: p === "all" ? undefined : p, cursor: c ?? undefined });
      setPosts((prev) => (c ? [...prev, ...res.posts] : res.posts));
      setCursor(res.cursor ?? null);
    } catch (e) {
      setError((e as Error).message || "Failed to load the vault.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load(platform);
  }, [platform, load]);

  const formatDate = (iso?: string | null) => {
    if (!iso) return "";
    const d = new Date(iso);
    return isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  };

  return (
    <div className="vault-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="vault-shell">
        <header className="vault-header">
          <div>
            <h1>📦 Vault</h1>
            <p className="vault-sub">Your imported archive — Facebook, Instagram, Threads.</p>
          </div>
          <button className="import-cta primary" onClick={() => navigate("/import")}>
            New Import
          </button>
        </header>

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

        {error && <p className="import-error-text">⚠ {error}</p>}

        {!loading && posts.length === 0 && (
          <div className="vault-empty">
            <p>Nothing here yet.</p>
            <p className="vault-empty-sub">Import a Facebook archive to populate your vault.</p>
            <button className="import-cta primary" onClick={() => navigate("/import")}>
              Start an import
            </button>
          </div>
        )}

        <div className="vault-grid">
          {posts.map((post) => (
            <article key={post.uri} className="vault-card">
              <div className="vault-card-meta">
                <span className={`vault-badge ${post.source_platform}`}>📦 {post.source_platform}</span>
                <span className="vault-date">{formatDate(post.original_ts)}</span>
              </div>
              {post.content_text && <p className="vault-card-text">{post.content_text}</p>}
              {post.media.length > 0 && (
                <div className={`vault-thumbs${post.media.length > 1 ? " multi" : ""}`}>
                  {post.media.slice(0, 4).map((cid) => (
                    <button key={cid} className="vault-thumb" onClick={() => setLightbox({ cid, text: post.content_text })}>
                      <img src={blobUrl(cid)} alt="Imported media" loading="lazy" />
                    </button>
                  ))}
                  {post.media.length > 4 && <span className="vault-thumb-more">+{post.media.length - 4}</span>}
                </div>
              )}
            </article>
          ))}
        </div>

        {loading && <div className="skeleton vault-skeleton" />}
        {cursor && !loading && (
          <button className="vault-load-more" onClick={() => load(platform, cursor)}>
            Load more
          </button>
        )}
      </div>
      <MobileNav />

      {lightbox && (
        <div className="vault-lightbox" onClick={() => setLightbox(null)}>
          <img src={blobUrl(lightbox.cid)} alt="Imported media" />
          {lightbox.text && <p>{lightbox.text}</p>}
          <button className="vault-lightbox-close" onClick={() => setLightbox(null)} aria-label="Close">
            ✕
          </button>
        </div>
      )}
    </div>
  );
}
