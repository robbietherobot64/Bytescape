/**
 * PrivacySafetySettings — mute list management (FR-26, BYTES-61).
 *
 * Settings spec §4.5: search users to mute, view the muted list, unmute.
 * The mute list is the authoritative management surface; the post-card ⋯
 * "Mute @handle" action is the quick-action sibling that feeds the same
 * `muted_accounts` table and fires `bytescape:muteListChanged` so this
 * screen stays in sync when both are open.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { ProfileHit } from "../../lib/search-api";
import type { MutedAccount } from "../../lib/mutes-api";
import { fetchMutes, muteAccount, unmuteAccount, searchUsers } from "../../lib/mutes-api";
import { fetchAccountInfo } from "../../lib/api";
import { showToast } from "../shared/Toast";

/** Avatar fallback: strip @, take first char. */
function avatarInitial(handle: string): string {
  return (handle.replace(/^@/, "").charAt(0) || "?").toUpperCase();
}

function Avatar({ url, handle }: { url?: string | null; handle: string }) {
  return (
    <div className="mute-avatar">
      {url ? (
        <img src={url} alt="" />
      ) : (
        <div className="avatar-fallback">{avatarInitial(handle)}</div>
      )}
    </div>
  );
}

export function PrivacySafetySettings() {
  const [viewerDid, setViewerDid] = useState<string | null>(null);
  const [muted, setMuted] = useState<MutedAccount[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  // Search state
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ProfileHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);

  // Per-row busy flags (mute/unmute in flight)
  const [busyDid, setBusyDid] = useState<string | null>(null);
  const [fadingDid, setFadingDid] = useState<string | null>(null);
  const debounceRef = useRef<number | null>(null);

  const load = useCallback(() => {
    setLoading(true);
    setLoadError(null);
    fetchMutes()
      .then((r) => setMuted(r.muted))
      .catch((err) => setLoadError(err instanceof Error ? err.message : "Failed to load mutes"))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    load();
    // Resolve the viewer's DID so search results can block self-mute.
    fetchAccountInfo()
      .then((info) => setViewerDid(info.did))
      .catch(() => setViewerDid(null));
    // Cross-surface sync: post-card mutes/unmutes refresh this list.
    const onListChanged = () => load();
    document.addEventListener("bytescape:muteListChanged", onListChanged);
    return () => {
      document.removeEventListener("bytescape:muteListChanged", onListChanged);
      if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    };
  }, [load]);

  // ── Search (300ms debounce, spec §6.3) ───────────────────────────
  useEffect(() => {
    if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    const q = query.trim();
    if (!q) {
      setResults([]);
      setSearchError(null);
      return;
    }
    setSearching(true);
    debounceRef.current = window.setTimeout(() => {
      searchUsers(q)
        .then((hits) => {
          // Exclude the viewer from results; the server also rejects self-mute.
          setResults(viewerDid ? hits.filter((h) => h.did !== viewerDid) : hits);
          setSearchError(null);
        })
        .catch((err) => {
          setResults([]);
          setSearchError(err instanceof Error ? err.message : "Search failed");
        })
        .finally(() => setSearching(false));
    }, 300);
    return () => {
      if (debounceRef.current !== null) window.clearTimeout(debounceRef.current);
    };
  }, [query, viewerDid]);

  const isMuted = useCallback(
    (did: string) => muted.some((m) => m.did === did),
    [muted],
  );

  const handleMute = useCallback(
    async (hit: ProfileHit) => {
      setBusyDid(hit.did);
      try {
        await muteAccount(hit.did);
        setMuted((prev) => {
          if (prev.some((m) => m.did === hit.did)) return prev;
          return [
            { did: hit.did, handle: hit.handle, display_name: hit.display_name ?? null, avatar_url: hit.avatar_url ?? null, created_at: new Date().toISOString() },
            ...prev,
          ];
        });
        showToast(`Muted @${hit.handle} — their posts won't appear in your feed`);
        document.dispatchEvent(new CustomEvent("bytescape:muteListChanged"));
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Failed to mute — try again", "error");
      } finally {
        setBusyDid(null);
      }
    },
    [],
  );

  const handleUnmute = useCallback(
    async (entry: MutedAccount) => {
      setBusyDid(entry.did);
      setFadingDid(entry.did);
      try {
        await unmuteAccount(entry.did);
        // Row fades out (200ms) then leaves the list (spec §6.4).
        window.setTimeout(() => {
          setMuted((prev) => prev.filter((m) => m.did !== entry.did));
          setFadingDid(null);
        }, 200);
        showToast(`Unmuted @${entry.handle}`);
        document.dispatchEvent(new CustomEvent("bytescape:muteListChanged"));
      } catch (err) {
        setFadingDid(null);
        showToast(err instanceof Error ? err.message : "Failed to unmute — try again", "error");
      } finally {
        setBusyDid(null);
      }
    },
    [],
  );

  return (
    <section className="privacy-safety" aria-label="Privacy and safety">
      <h2 className="settings-section-title">Privacy &amp; Safety</h2>
      <p className="settings-section-desc">
        Muting an account hides their posts from your feed and suppresses their
        notifications. Mutes are one-directional — they won't know.
      </p>

      {/* ── Search + add ─────────────────────────────────────────── */}
      <div className="mute-search">
        <label className="mute-search-label" htmlFor="mute-search-input">
          Muted accounts
        </label>
        <input
          id="mute-search-input"
          className="mute-search-input"
          type="search"
          placeholder="> Search users to mute..."
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          aria-label="Search users to mute"
        />
        {searching && <div className="search-spinner" aria-label="Searching" />}
        {searchError && <div className="mute-search-error">{searchError}</div>}
        {query.trim() && !searching && results.length === 0 && !searchError && (
          <div className="mute-search-empty">No users found</div>
        )}
        {results.length > 0 && (
          <ul className="mute-search-results" aria-live="polite">
            {results.map((hit) => {
              const already = isMuted(hit.did);
              const busy = busyDid === hit.did;
              return (
                <li key={hit.did} className="mute-search-result">
                  <Avatar url={hit.avatar_url} handle={hit.handle} />
                  <div className="mute-user-info">
                    <span className="mute-user-name">{hit.display_name || hit.handle}</span>
                    <span className="mute-user-handle">@{hit.handle}</span>
                  </div>
                  <button
                    className="mute-btn"
                    disabled={already || busy}
                    onClick={() => handleMute(hit)}
                    aria-label={`Mute @${hit.handle}`}
                  >
                    {busy ? "…" : already ? "Already muted" : "🔇 Mute"}
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>

      {/* ── Muted accounts list ──────────────────────────────────── */}
      {loading ? (
        <div className="mute-list-loading">Loading muted accounts…</div>
      ) : loadError ? (
        <div className="mute-list-error">
          {loadError}{" "}
          <button className="mute-retry" onClick={load}>
            Retry
          </button>
        </div>
      ) : muted.length === 0 ? (
        <div className="mute-empty">
          <div className="mute-empty-icon">🔇</div>
          <div className="mute-empty-title">No muted accounts</div>
          <div className="mute-empty-desc">
            Muted users' posts won't appear in your feed, and their notifications
            will be suppressed.
          </div>
        </div>
      ) : (
        <ul className="mute-list">
          {muted.map((entry) => (
            <li
              key={entry.did}
              className={`mute-row${fadingDid === entry.did ? " fading" : ""}`}
            >
              <Avatar url={entry.avatar_url} handle={entry.handle} />
              <div className="mute-user-info">
                <span className="mute-user-name">{entry.display_name || entry.handle}</span>
                <span className="mute-user-handle">@{entry.handle}</span>
                <span className="mute-date">
                  Muted on {new Date(entry.created_at).toLocaleDateString()}
                </span>
              </div>
              <button
                className="unmute-btn"
                disabled={busyDid === entry.did}
                onClick={() => handleUnmute(entry)}
                aria-label={`Unmute @${entry.handle}`}
              >
                {busyDid === entry.did ? "…" : "🔊 Unmute"}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
