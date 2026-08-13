/**
 * FollowingScreen — feed source management (spec: following.md, FR-4/FR-10).
 *
 * Four source-type tabs (Following / Feeds / Hashtags / Subscriptions),
 * mutual-follow detection from the bidirectional `appview_follows` join,
 * in-list search, bulk unfollow/unsubscribe with confirmation, and
 * account-type badges (`📦` bytescape-hosted / `🦋` bluesky-hosted).
 *
 * Data: GET /api/feed/sources (grouped, mutual flags) + DELETE
 * /api/feed/sources (unfollow / unsubscribe). AD-00: Bluesky-only — no
 * Mastodon/Lemmy/RSS platform tabs; AD-01b: the PDS split is invisible here.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { fetchSources, removeSource, type SourcesResponse } from "../lib/feed-api";
import type { SourceItem } from "../lib/types";

type TabId = "following" | "feeds" | "hashtags" | "subscriptions";

const TABS: Array<{ id: TabId; label: string; icon: string }> = [
  { id: "following", label: "Following", icon: "👤" },
  { id: "feeds", label: "Feeds", icon: "📡" },
  { id: "hashtags", label: "Hashtags", icon: "#" },
  { id: "subscriptions", label: "Subscriptions", icon: "🔔" },
];

function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}

/** Parse "@handle" out of a label like "Mika (@mika.dev)". */
function handleFromLabel(label: string): string | null {
  const m = label.match(/@([\w.\-]+)/);
  return m ? m[1]! : null;
}

/** Account-type badge: `📦` bytescape-hosted, `🦋` bluesky-hosted (from
 *  `appview_profiles.user_type` — the server currently labels all follows
 *  `bytescape`; the badge renders from the platform field when present). */
function accountBadge(item: SourceItem): string {
  if (item.platform === "feed") return "🦋";
  if (item.platform === "bytescape") return "📦";
  return "🦋";
}

function Avatar({ src, name, size = 36 }: { src?: string | null; name: string; size?: number }) {
  const initial = (name.trim().replace(/^@/, "")[0] ?? "?").toUpperCase();
  return (
    <span className="fol-avatar" style={{ width: size, height: size, fontSize: size * 0.45 }} aria-hidden="true">
      {src ? <img src={src} alt="" /> : initial}
    </span>
  );
}

interface RowProps {
  item: SourceItem;
  tab: TabId;
  bulkMode: boolean;
  selected: boolean;
  onToggleSelect: () => void;
  onAction: (item: SourceItem) => void;
}

/** A single followed account / feed / hashtag / subscription row. */
function SourceRow({ item, tab, bulkMode, selected, onToggleSelect, onAction }: RowProps) {
  const handle = handleFromLabel(item.label) ?? item.handle ?? "";
  const displayName = item.label.replace(/\s*\(@[\w.\-]+\)\s*$/, "");

  return (
    <div className={`fol-row${selected ? " selected" : ""}`}>
      {bulkMode && (
        <input
          type="checkbox"
          className="fol-row-check"
          checked={selected}
          onChange={onToggleSelect}
          aria-label={`Select ${item.label}`}
        />
      )}
      {tab === "following" ? (
        <>
          <Avatar src={item.avatar_url} name={item.label} />
          <span className="fol-row-name">{displayName}</span>
          <span className="fol-row-handle">@{handle}</span>
          {item.mutual && <span className="fol-mutual">⇄ mutual</span>}
          <span className="fol-badge" title={item.platform === "bytescape" ? "bytescape home" : "bluesky"}>
            {accountBadge(item)}
          </span>
        </>
      ) : (
        <>
          <span className="fol-row-icon">{item.icon ?? (tab === "hashtags" ? "#" : "📡")}</span>
          <span className="fol-row-name">{item.label}</span>
          <span className="fol-row-handle">{tab === "hashtags" ? "followed hashtag" : tab === "feeds" ? "feed generator" : "subscription"}</span>
        </>
      )}
      <button className="fol-row-action" onClick={() => onAction(item)} aria-label={`Actions for ${item.label}`}>
        {bulkMode ? "" : "▾"}
      </button>
    </div>
  );
}

export function FollowingScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [data, setData] = useState<SourcesResponse | null>(null);
  const [activeTab, setActiveTab] = useState<TabId>("following");
  const [searchQuery, setSearchQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [bulkMode, setBulkMode] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmItem, setConfirmItem] = useState<SourceItem | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setData(await fetchSources());
    } catch (e) {
      setError((e as Error).message || "Failed to load your feed sources.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const itemsFor = (tab: TabId): SourceItem[] => {
    if (!data) return [];
    switch (tab) {
      case "following":
        return data.following;
      case "feeds":
        return data.feeds;
      case "hashtags":
        return data.hashtags;
      case "subscriptions":
        return data.subscriptions;
    }
  };

  // Client-side instant filter by handle/display name/hashtag.
  const filtered = useMemo(() => {
    const items = itemsFor(activeTab);
    const q = searchQuery.trim().toLowerCase();
    if (!q) return items;
    return items.filter((it) => it.label.toLowerCase().includes(q) || it.handle?.toLowerCase().includes(q));
  }, [data, activeTab, searchQuery]);

  const mutuals = useMemo(
    () => filtered.filter((it) => it.mutual),
    [filtered],
  );
  const nonMutuals = useMemo(
    () => filtered.filter((it) => !it.mutual),
    [filtered],
  );

  const counts = useMemo(() => {
    if (!data) return { following: 0, feeds: 0, hashtags: 0, subscriptions: 0 };
    return {
      following: data.following.length,
      feeds: data.feeds.length,
      hashtags: data.hashtags.length,
      subscriptions: data.subscriptions.length,
    };
  }, [data]);

  const toggleSelect = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const removeOne = async (item: SourceItem, tab: TabId) => {
    setBusy(true);
    try {
      if (tab === "following") {
        if (!item.did) throw new Error("missing DID");
        await removeSource({ type: "follow", target: item.did });
      } else {
        const type = tab === "feeds" ? "feed" : tab === "hashtags" ? "hashtag" : "subscription";
        if (!item.target) throw new Error("missing target");
        await removeSource({ type, target: item.target });
      }
      showToast(tab === "following" ? `Unfollowed ${item.label}` : `Removed ${item.label}`);
      setData((prev) => {
        if (!prev) return prev;
        const next = { ...prev };
        const key = tab === "following" ? "following" : tab === "feeds" ? "feeds" : tab === "hashtags" ? "hashtags" : "subscriptions";
        next[key] = prev[key].filter((it) => it.id !== item.id);
        return next;
      });
      setSelected((prev) => {
        const next = new Set(prev);
        next.delete(item.id);
        return next;
      });
    } catch (e) {
      showToast((e as Error).message || "Action failed", "error");
    } finally {
      setBusy(false);
      setConfirmItem(null);
    }
  };

  const removeSelected = async () => {
    const items = itemsFor(activeTab).filter((it) => selected.has(it.id));
    if (items.length === 0) return;
    setBusy(true);
    let ok = 0;
    for (const item of items) {
      try {
        if (activeTab === "following") {
          if (!item.did) continue;
          await removeSource({ type: "follow", target: item.did });
        } else {
          const type = activeTab === "feeds" ? "feed" : activeTab === "hashtags" ? "hashtag" : "subscription";
          if (!item.target) continue;
          await removeSource({ type, target: item.target });
        }
        ok++;
      } catch {
        /* count failures below */
      }
    }
    setBusy(false);
    setBulkMode(false);
    setSelected(new Set());
    setConfirmItem(null);
    if (ok > 0) {
      showToast(activeTab === "following" ? `Unfollowed ${ok} account${ok === 1 ? "" : "s"}` : `Removed ${ok} item${ok === 1 ? "" : "s"}`);
      await load();
    } else {
      showToast("Nothing removed — check your connection", "error");
    }
  };

  const confirmLabel = (item: SourceItem): string => {
    if (activeTab === "following") return `Unfollow ${item.label}?`;
    if (activeTab === "feeds") return `Unsubscribe from ${item.label}?`;
    if (activeTab === "hashtags") return `Remove ${item.label}?`;
    return `Unsubscribe from ${item.label}?`;
  };

  const clearSearch = () => setSearchQuery("");

  return (
    <div className="following-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="following-shell">
        <header className="following-header">
          <div>
            <h1>👥 Following</h1>
            <p className="following-sub">
              Every source in your feed — people, feeds, hashtags, subscriptions.
              Manage them here or from the feed sidebar.
            </p>
          </div>
          <div className="following-header-actions">
            <button className="fol-find-btn" onClick={() => navigate("/social-graph")}>
              🔍 Find Friends
            </button>
          </div>
        </header>

        {/* Source-type tabs */}
        <div className="fol-tabs" role="tablist" aria-label="Feed sources">
          {TABS.map((t) => (
            <button
              key={t.id}
              role="tab"
              aria-selected={activeTab === t.id}
              className={`fol-tab${activeTab === t.id ? " active" : ""}`}
              onClick={() => {
                setActiveTab(t.id);
                setSelected(new Set());
                setBulkMode(false);
              }}
            >
              <span className="fol-tab-icon">{t.icon}</span> {t.label}
              <span className="fol-tab-count">{counts[t.id]}</span>
            </button>
          ))}
        </div>

        {/* Search + bulk toggle */}
        <div className="fol-toolbar">
          <div className="fol-search">
            <input
              type="search"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={`Search ${activeTab === "following" ? "following" : activeTab === "feeds" ? "feeds" : activeTab === "hashtags" ? "hashtags" : "subscriptions"}…`}
              aria-label={`Search ${activeTab} list`}
              role="searchbox"
            />
            {searchQuery && (
              <button className="fol-search-clear" onClick={clearSearch} aria-label="Clear search">✕</button>
            )}
          </div>
          <button
            className={`fol-bulk-toggle${bulkMode ? " active" : ""}`}
            onClick={() => {
              setBulkMode((v) => !v);
              setSelected(new Set());
            }}
          >
            ☑ Select
          </button>
        </div>

        {error && (
          <div className="fol-error">
            ⚠ {error}
            <button onClick={() => void load()}>Retry</button>
          </div>
        )}

        {loading && !data ? (
          <div className="fol-list">
            {Array.from({ length: 6 }).map((_, i) => (
              <div key={i} className="fol-row skeleton" style={{ height: 44, margin: "0 12px 6px" }} />
            ))}
          </div>
        ) : (
          <div className="fol-list">
            {activeTab === "following" && (
              <>
                <div className="fol-section-header">── Mutuals ({mutuals.length}) ──</div>
                {mutuals.length === 0 && (
                  <div className="fol-empty">
                    <p>No mutual follows yet.</p>
                    <span>Mutuals are accounts that follow you back.</span>
                  </div>
                )}
                {mutuals.map((item) => (
                  <SourceRow
                    key={item.id}
                    item={item}
                    tab={activeTab}
                    bulkMode={bulkMode}
                    selected={selected.has(item.id)}
                    onToggleSelect={() => toggleSelect(item.id)}
                    onAction={() => setConfirmItem(item)}
                  />
                ))}
                <div className="fol-section-header">── Following ({nonMutuals.length}) ──</div>
                {nonMutuals.length === 0 && (
                  <div className="fol-empty">
                    <p>No other follows yet.</p>
                    <span>Find friends via the social graph, or follow people from their profiles.</span>
                  </div>
                )}
                {nonMutuals.map((item) => (
                  <SourceRow
                    key={item.id}
                    item={item}
                    tab={activeTab}
                    bulkMode={bulkMode}
                    selected={selected.has(item.id)}
                    onToggleSelect={() => toggleSelect(item.id)}
                    onAction={() => setConfirmItem(item)}
                  />
                ))}
              </>
            )}

            {activeTab === "feeds" && (
              <>
                {data?.feeds.length === 0 && (
                  <div className="fol-empty">
                    <p>No feed subscriptions yet.</p>
                    <span>Discover feeds on Bluesky or add them from the feed sidebar.</span>
                  </div>
                )}
                {filtered.map((item) => (
                  <SourceRow
                    key={item.id}
                    item={item}
                    tab={activeTab}
                    bulkMode={bulkMode}
                    selected={selected.has(item.id)}
                    onToggleSelect={() => toggleSelect(item.id)}
                    onAction={() => setConfirmItem(item)}
                  />
                ))}
              </>
            )}

            {activeTab === "hashtags" && (
              <>
                {data?.hashtags.length === 0 && (
                  <div className="fol-empty">
                    <p>No hashtags followed yet.</p>
                    <span>Add hashtags from your feed sidebar.</span>
                  </div>
                )}
                {filtered.map((item) => (
                  <SourceRow
                    key={item.id}
                    item={item}
                    tab={activeTab}
                    bulkMode={bulkMode}
                    selected={selected.has(item.id)}
                    onToggleSelect={() => toggleSelect(item.id)}
                    onAction={() => setConfirmItem(item)}
                  />
                ))}
              </>
            )}

            {activeTab === "subscriptions" && (
              <>
                {data?.subscriptions.length === 0 && (
                  <div className="fol-empty">
                    <p>No subscriptions yet.</p>
                    <span>Subscriptions will be available as new source types are added.</span>
                  </div>
                )}
                {filtered.map((item) => (
                  <SourceRow
                    key={item.id}
                    item={item}
                    tab={activeTab}
                    bulkMode={bulkMode}
                    selected={selected.has(item.id)}
                    onToggleSelect={() => toggleSelect(item.id)}
                    onAction={() => setConfirmItem(item)}
                  />
                ))}
              </>
            )}

            {filtered.length === 0 && searchQuery.trim() && (
              <div className="fol-empty">
                <p>No results for “{searchQuery.trim()}”</p>
                <button className="fol-clear-link" onClick={clearSearch}>Clear search</button>
              </div>
            )}

            {!loading && data && filtered.length === 0 && !searchQuery.trim() && activeTab === "following" && (
              <div className="fol-empty">
                <p>You're not following anyone yet.</p>
                <button className="fol-clear-link" onClick={() => navigate("/social-graph")}>
                  Find friends from your imported contacts →
                </button>
              </div>
            )}
          </div>
        )}

        {/* Bulk action bar */}
        {bulkMode && selected.size > 0 && (
          <div className="fol-bulk-bar">
            <span>{selected.size} selected</span>
            <button
              className="fol-bulk-cancel"
              onClick={() => {
                setBulkMode(false);
                setSelected(new Set());
              }}
            >
              Cancel
            </button>
            <button className="fol-bulk-apply" disabled={busy} onClick={() => setConfirmItem({ id: "__bulk__", label: `${selected.size} items` })}>
              {activeTab === "following" ? `Unfollow selected (${selected.size})` : `Unsubscribe selected (${selected.size})`}
            </button>
          </div>
        )}

        {/* Confirmation dialog */}
        {confirmItem && (
          <div className="delete-overlay" role="dialog" aria-modal="true">
            <div className="delete-popup">
              <h3>{confirmItem.id === "__bulk__" ? "Confirm bulk action" : confirmLabel(confirmItem)}</h3>
              <p className="dp-item-name">
                {confirmItem.id === "__bulk__" ? `${selected.size} accounts` : confirmItem.label}
              </p>
              <p className="dp-warning">
                {activeTab === "following"
                  ? "Their posts will no longer appear in your feed."
                  : "This source will no longer appear in your feed."}
              </p>
              <div className="dp-actions">
                <button className="dp-cancel" autoFocus onClick={() => setConfirmItem(null)}>Cancel</button>
                <button
                  className="dp-confirm"
                  disabled={busy}
                  onClick={() =>
                    confirmItem.id === "__bulk__"
                      ? void removeSelected()
                      : void removeOne(confirmItem, activeTab)
                  }
                >
                  {activeTab === "following" ? "Unfollow" : activeTab === "feeds" ? "Unsubscribe" : "Remove"}
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
      <MobileNav />
    </div>
  );
}
