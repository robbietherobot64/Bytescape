/**
 * SearchScreen — cross-PDS cross-lexicon search (FR-29, BYTES-57).
 *
 * One query, six lexicon families: posts, profiles, events, archive,
 * marketplace, and group chat. Results render grouped by lexicon type; the
 * server returns them already bucketed and measures `took_ms` against the
 * §8 budget (3s p95). Debounced 300ms, same primitive as the sidebar search.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  searchAll,
  SEARCH_GROUP_ORDER,
  SEARCH_GROUP_META,
  type SearchGroupKey,
  type SearchResponse,
  type PostHit,
  type ProfileHit,
  type EventHit,
  type ArchiveHit,
  type MarketplaceHit,
  type ChatHit,
} from "../lib/search-api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { displayHandle, formatTime } from "../lib/format";

function formatDate(iso: string): string {
  const d = new Date(iso);
  return isNaN(d.getTime())
    ? iso
    : d.toLocaleDateString(undefined, {
        year: "numeric",
        month: "short",
        day: "numeric",
      });
}

function snippet(text: string | null | undefined, max = 140): string {
  const t = (text ?? "").trim();
  if (t.length <= max) return t;
  return `${t.slice(0, max)}…`;
}

export function SearchScreen({ userHandle }: { userHandle?: string }) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResponse | null>(null);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const runSearch = useCallback(async (q: string) => {
    const trimmed = q.trim();
    if (!trimmed) {
      setResults(null);
      setSearching(false);
      setError(null);
      return;
    }
    setSearching(true);
    setError(null);
    try {
      const res = await searchAll(trimmed);
      setResults(res);
    } catch (e) {
      setError((e as Error).message || "Search failed.");
      setResults(null);
    } finally {
      setSearching(false);
    }
  }, []);

  const handleChange = useCallback(
    (value: string) => {
      setQuery(value);
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => void runSearch(value), 300);
    },
    [runSearch],
  );

  // Re-run on mount when the URL carries a `?q=` (deep link from Media screen).
  useEffect(() => {
    const q = new URLSearchParams(window.location.search).get("q") ?? "";
    if (q) {
      setQuery(q);
      void runSearch(q);
    }
    inputRef.current?.focus();
    return () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
    };
  }, [runSearch]);

  const groupCount = (key: SearchGroupKey) => results?.groups[key].length ?? 0;
  const totalHits = results
    ? SEARCH_GROUP_ORDER.reduce((acc, k) => acc + groupCount(k), 0)
    : 0;

  return (
    <div className="search-screen">
      <TabBar activeTab="search" onTabChange={() => {}} userHandle={userHandle} />
      <div className="search-shell">
        <header className="search-header">
          <h1>🔍 Search</h1>
          <p className="search-sub">
            One query across every lexicon — posts, profiles, events, archive,
            marketplace, and group chat.
          </p>
        </header>

        <div className="search-box">
          <input
            ref={inputRef}
            type="search"
            value={query}
            onChange={(e) => handleChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                if (debounceRef.current) clearTimeout(debounceRef.current);
                void runSearch(query);
              }
              if (e.key === "Escape") {
                setQuery("");
                setResults(null);
              }
            }}
            placeholder="> search posts, people, events, listings, chat…"
            aria-label="Search across all content"
          />
          {searching && <div className="search-spinner" aria-hidden="true" />}
        </div>

        {error && <p className="import-error-text">⚠ {error}</p>}

        {results && !searching && totalHits === 0 && (
          <div className="search-empty-state">
            <p>No results for “{results.query}”.</p>
            <p className="search-empty-sub">
              Try a different term — search covers posts, profiles, events,
              archive imports, marketplace listings, and group chat.
            </p>
          </div>
        )}

        {results && totalHits > 0 && (
          <div className="search-results-summary" aria-live="polite">
            {totalHits} result{totalHits === 1 ? "" : "s"} for “{results.query}”
            {results.took_ms > 0 && ` · ${results.took_ms}ms`}
          </div>
        )}

        {/* Grouped results by lexicon type */}
        <div className="search-groups">
          {SEARCH_GROUP_ORDER.map((key) => {
            const hits = results?.groups[key] ?? [];
            if (hits.length === 0) return null;
            const meta = SEARCH_GROUP_META[key];
            return (
              <section key={key} className="search-group" aria-label={meta.label}>
                <h2 className="search-group-title">
                  <span className="search-group-icon">{meta.icon}</span>
                  {meta.label}
                  <span className="search-group-count">{hits.length}</span>
                </h2>
                <div className="search-group-body">
                  {key === "posts" &&
                    (results!.groups.posts as PostHit[]).map((h) => (
                      <div key={h.uri} className="search-hit">
                        <div className="search-hit-head">
                          <span className="search-hit-title">{snippet(h.text)}</span>
                          <span className="search-hit-meta">{displayHandle(h.author_handle)} · {formatTime(h.created_at)}</span>
                        </div>
                        {h.has_media && <span className="search-hit-tag">🎞 media</span>}
                      </div>
                    ))}
                  {key === "profiles" &&
                    (results!.groups.profiles as ProfileHit[]).map((h) => (
                      <div key={h.did} className="search-hit">
                        <div className="search-hit-avatar">
                          {h.avatar_url ? (
                            <img src={h.avatar_url} alt="" />
                          ) : (
                            <span className="avatar-fallback">
                              {(h.display_name ?? h.handle).replace(/^@/, "").charAt(0).toUpperCase() || "?"}
                            </span>
                          )}
                        </div>
                        <div className="search-hit-main">
                          <span className="search-hit-title">{h.display_name || h.handle}</span>
                          <span className="search-hit-meta">{displayHandle(h.handle)}</span>
                          {h.description && <p className="search-hit-desc">{snippet(h.description, 120)}</p>}
                        </div>
                      </div>
                    ))}
                  {key === "events" &&
                    (results!.groups.events as EventHit[]).map((h) => (
                      <div key={h.uri} className="search-hit">
                        <div className="search-hit-main">
                          <span className="search-hit-title">📅 {h.title}</span>
                          <span className="search-hit-meta">{formatDate(h.start_time)}{h.author_handle ? ` · ${displayHandle(h.author_handle)}` : ""}</span>
                          {h.description && <p className="search-hit-desc">{snippet(h.description, 120)}</p>}
                        </div>
                      </div>
                    ))}
                  {key === "archive" &&
                    (results!.groups.archive as ArchiveHit[]).map((h) => (
                      <div key={h.uri} className="search-hit">
                        <div className="search-hit-main">
                          <span className="search-hit-title">📦 {h.text ? snippet(h.text, 100) : "(no text)"}</span>
                          <span className="search-hit-meta">
                            {h.source_platform} · {h.original_ts ? formatDate(h.original_ts) : ""}
                            {h.media.length > 0 && ` · ${h.media.length} media`}
                          </span>
                        </div>
                      </div>
                    ))}
                  {key === "marketplace" &&
                    (results!.groups.marketplace as MarketplaceHit[]).map((h) => (
                      <div key={h.uri} className="search-hit">
                        <div className="search-hit-main">
                          <span className="search-hit-title">
                            🛒 {h.title}
                            {h.price && <span className="search-hit-price">{h.price}</span>}
                          </span>
                          <span className="search-hit-meta">
                            {h.category ?? "listing"}{h.author_handle ? ` · ${displayHandle(h.author_handle)}` : ""}
                          </span>
                          {h.description && <p className="search-hit-desc">{snippet(h.description, 120)}</p>}
                        </div>
                      </div>
                    ))}
                  {key === "chat" &&
                    (results!.groups.chat as ChatHit[]).map((h) => (
                      <div key={h.uri} className="search-hit">
                        <div className="search-hit-main">
                          <span className="search-hit-title">💬 {snippet(h.content)}</span>
                          <span className="search-hit-meta">
                            {h.author_handle ? displayHandle(h.author_handle) : "group chat"} · {formatTime(h.created_at)}
                          </span>
                        </div>
                      </div>
                    ))}
                </div>
              </section>
            );
          })}
        </div>
      </div>
      <MobileNav />
    </div>
  );
}
