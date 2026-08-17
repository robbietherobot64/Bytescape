import { useState, useEffect } from 'react';
import { api } from '../utils/api';

interface GameEntry {
  id: number;
  name: string;
  description: string;
  url: string;
  logo_url: string | null;
  category: string;
  featured: boolean;
}

interface GamesResponse {
  games: GameEntry[];
  count: number;
}

interface CategoriesResponse {
  categories: string[];
}

export default function GamesScreen() {
  const [games, setGames] = useState<GameEntry[]>([]);
  const [categories, setCategories] = useState<string[]>([]);
  const [activeCategory, setActiveCategory] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api<CategoriesResponse>('/api/games/categories')
      .then(res => setCategories(res.categories || []))
      .catch(() => {});
  }, []);

  useEffect(() => {
    setLoading(true);
    setError(null);
    const url = activeCategory
      ? `/api/games?category=${encodeURIComponent(activeCategory)}`
      : '/api/games';
    api<GamesResponse>(url)
      .then(res => setGames(res.games || []))
      .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Failed to load games'))
      .finally(() => setLoading(false));
  }, [activeCategory]);

  return (
    <div className="screen games-screen">
      <div className="games-header">
        <h1 className="games-title">🎮 Games</h1>
        <p className="games-subtitle">
          AT Protocol games you can play with your Bluesky identity. Bytescape is a discovery portal — each game runs on its own site.
        </p>
      </div>

      {categories.length > 0 && (
        <div className="games-categories">
          <button
            className={`games-cat-btn ${activeCategory === '' ? 'active' : ''}`}
            onClick={() => setActiveCategory('')}
          >
            All
          </button>
          {categories.map(cat => (
            <button
              key={cat}
              className={`games-cat-btn ${activeCategory === cat ? 'active' : ''}`}
              onClick={() => setActiveCategory(cat)}
            >
              {cat}
            </button>
          ))}
        </div>
      )}

      {loading ? (
        <div className="games-loading">Loading games...</div>
      ) : error ? (
        <div className="games-error">{error}</div>
      ) : games.length === 0 ? (
        <div className="games-empty">
          <p>No games found in this category yet.</p>
        </div>
      ) : (
        <div className="games-grid">
          {games.map(game => (
            <a
              key={game.id}
              href={game.url}
              target="_blank"
              rel="noopener noreferrer"
              className={`game-card ${game.featured ? 'game-card-featured' : ''}`}
            >
              <div className="game-card-logo">
                {game.logo_url ? (
                  <img src={game.logo_url} alt="" className="game-card-logo-img" />
                ) : (
                  <span className="game-card-logo-fallback">🎮</span>
                )}
              </div>
              <div className="game-card-body">
                <div className="game-card-title">
                  {game.name}
                  {game.featured && <span className="game-card-featured-badge">★ Featured</span>}
                </div>
                <div className="game-card-category">{game.category}</div>
                <p className="game-card-desc">{game.description}</p>
                <span className="game-card-play">▶ Play</span>
              </div>
            </a>
          ))}
        </div>
      )}
    </div>
  );
}
