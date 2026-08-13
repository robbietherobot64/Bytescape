/**
 * GamesScreen — the AT Protocol games directory (FR-18, BYTES-64).
 *
 * Bytescape is a discovery portal, not a game platform: games are listed
 * here so users can find and play them, signing in with their Bluesky
 * identity (each game runs its own AT Protocol OAuth). Bytescape never
 * hosts game code — every entry links out to the game's own site.
 *
 * Screen spec: wiki/product/prd.md §FR-18. Stack: React 19 + Vite + TS,
 * TabBar/MobileNav chrome shared with the rest of the app.
 */
import { useEffect, useState } from "react";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { fetchGames, fetchGameCategories, type GameEntry } from "../lib/games-api";

/** Deterministic seeded hue from a string (matches events placeholder). */
function hueFromName(name: string): number {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360;
  return h;
}

/** Game tile visual: logo when present, else a seeded monogram gradient. */
function GameVisual({ game }: { game: GameEntry }) {
  if (game.logo_url) {
    return <img className="game-card-logo" src={game.logo_url} alt="" loading="lazy" />;
  }
  const hue = hueFromName(game.name);
  return (
    <div
      className="game-card-logo game-card-fallback"
      style={{ background: `linear-gradient(135deg, hsl(${hue} 55% 24%), hsl(${(hue + 40) % 360} 55% 12%))` }}
      aria-hidden="true"
    >
      <span>{game.name.replace(/^@/, "").charAt(0).toUpperCase() || "?"}</span>
    </div>
  );
}

export function GamesScreen({ userHandle }: { userHandle?: string }) {
  const [games, setGames] = useState<GameEntry[]>([]);
  const [categories, setCategories] = useState<string[]>([]);
  const [category, setCategory] = useState<string | null>(null);
  const [status, setStatus] = useState<"loading" | "error" | "ready">("loading");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    fetchGameCategories().then((c) => setCategories(c)).catch(() => {});
  }, []);

  useEffect(() => {
    let cancelled = false;
    setStatus("loading");
    setError(null);
    fetchGames(category ?? undefined)
      .then((res) => {
        if (cancelled) return;
        setGames(res.games);
        setStatus("ready");
      })
      .catch((e) => {
        if (cancelled) return;
        setStatus("error");
        setError((e as Error).message || "Could not load the games directory.");
      });
    return () => {
      cancelled = true;
    };
  }, [category]);

  return (
    <div className="games-screen">
      <TabBar activeTab="games" onTabChange={() => {}} userHandle={userHandle} />

      <div className="games-shell">
        <header className="games-header">
          <div>
            <h1>🎮 Games</h1>
            <p className="games-sub">
              A directory of AT Protocol games. Log in with your Bluesky
              identity and play — no account creation, no game code hosted
              here. Every entry links out to the game's own site.
            </p>
          </div>
          {categories.length > 0 && (
            <div className="games-categories" role="group" aria-label="Filter by category">
              <button
                className={`game-cat-chip${category === null ? " active" : ""}`}
                aria-pressed={category === null}
                onClick={() => setCategory(null)}
              >
                All
              </button>
              {categories.map((c) => (
                <button
                  key={c}
                  className={`game-cat-chip${category === c ? " active" : ""}`}
                  aria-pressed={category === c}
                  onClick={() => setCategory(category === c ? null : c)}
                >
                  {c}
                </button>
              ))}
            </div>
          )}
        </header>

        {error && status === "error" && (
          <div className="games-empty">
            <p>⚠ Something went wrong</p>
            <p className="games-empty-sub">{error}</p>
          </div>
        )}

        {status === "ready" && games.length === 0 && (
          <div className="games-empty">
            <p>🎮 No games here yet</p>
            <p className="games-empty-sub">
              {category ? "Try another category." : "The directory is being seeded."}
            </p>
          </div>
        )}

        {status === "ready" && games.length > 0 && (
          <div className="games-grid">
            {games.map((g) => (
              <a
                key={g.id}
                className={`game-card${g.featured ? " featured" : ""}`}
                href={g.url}
                target="_blank"
                rel="noopener noreferrer"
                title={`Play ${g.name} — opens in a new tab`}
              >
                <GameVisual game={g} />
                <div className="game-card-body">
                  <div className="game-card-title-row">
                    <h3 className="game-card-title">{g.name}</h3>
                    {g.featured && <span className="game-card-featured">FEATURED</span>}
                  </div>
                  <p className="game-card-desc">{g.description}</p>
                  <div className="game-card-meta">
                    {g.category && <span className="game-card-cat">{g.category}</span>}
                    <span className="game-card-play">{"> PLAY"} ↗</span>
                  </div>
                </div>
              </a>
            ))}
          </div>
        )}

        {status === "loading" && (
          <div className="games-grid">
            {Array.from({ length: 3 }, (_, i) => (
              <div key={i} className="skeleton game-skeleton-card" />
            ))}
          </div>
        )}

        <p className="games-footer-note">
          Signed in with your Bluesky identity? Most of these games use AT
          Protocol OAuth — just tap PLAY and authorize with your existing
          account.
        </p>
      </div>

      <MobileNav />
    </div>
  );
}
