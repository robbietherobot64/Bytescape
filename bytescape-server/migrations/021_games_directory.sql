-- Migration 021: Games directory + exchange categories (FR-18, BYTES-64).
-- Creates: games, exchange_categories
--
-- Games is a discovery portal (FR-18): a simple directory of AT Protocol
-- games users can log into with their Bluesky identity. Bytescape never
-- hosts game code — entries link out to the game's own site.
--
-- exchange_categories is the app-DB seed set for marketplace listing
-- categories (exchange screen spec §1.2), admin-extendable.

CREATE TABLE IF NOT EXISTS games (
    id          SERIAL PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    url         TEXT NOT NULL,               -- link out target (game's own site)
    logo_url    TEXT,                        -- optional icon / cover image URL
    category    TEXT,                        -- e.g. 'card', 'rpg', 'arcade', 'puzzle'
    featured    BOOLEAN NOT NULL DEFAULT FALSE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_games_featured ON games(featured);
CREATE INDEX IF NOT EXISTS idx_games_category ON games(category);

-- Seed directory (FR-18): AT Protocol games users can sign into with their
-- Bluesky identity. No hosting — each entry links out to the game.
INSERT INTO games (name, description, url, logo_url, category, featured) VALUES
    ('Skies of the Lost', 'A card battle game played entirely over DMs. Build a deck from your Bluesky network and challenge anyone, anywhere.', 'https://skiesofthelost.com', NULL, 'card', TRUE),
    ('PokéSky', 'Catch, train, and battle creatures using your Bluesky identity. Trade with friends and climb the leaderboard.', 'https://pokesky.net', NULL, 'rpg', TRUE),
    ('Firehose Defense', 'A live tower-defense game on the AT Protocol. Your mutuals march out to fight for you while the rest of the firehose streams down as enemies.', 'https://atmosphere.games', NULL, 'arcade', TRUE)
ON CONFLICT (name) DO NOTHING;

-- Marketplace category seed (exchange screen spec §1.2).
CREATE TABLE IF NOT EXISTS exchange_categories (
    id         SERIAL PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    position   INT NOT NULL DEFAULT 0
);

INSERT INTO exchange_categories (name, position) VALUES
    ('For Sale', 1),
    ('Free', 2),
    ('Housing', 3),
    ('Jobs', 4),
    ('Services', 5),
    ('Community', 6),
    ('ISO', 7)
ON CONFLICT (name) DO NOTHING;
