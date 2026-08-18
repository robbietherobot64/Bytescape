import { useState, useCallback, useRef } from 'react';
import { api } from '../utils/api';

interface PostHit {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name: string | null;
  text: string;
  created_at: string;
  has_media: boolean;
}

interface ProfileHit {
  did: string;
  handle: string;
  display_name: string | null;
  description: string | null;
  avatar_url: string | null;
}

interface EventHit {
  uri: string;
  title: string;
  description: string | null;
  start_time: string;
  location: { name?: string } | null;
  author_handle: string;
}

interface ArchiveHit {
  uri: string;
  source_platform: string;
  text: string | null;
  media: string[];
  original_ts: string | null;
  author_handle: string;
}

interface MarketplaceHit {
  uri: string;
  title: string;
  description: string | null;
  price: string | null;
  category: string | null;
  image_urls: string[];
  author_handle: string;
}

interface ChatHit {
  uri: string;
  room_uri: string;
  content: string;
  author_handle: string;
  created_at: string;
}

interface SearchResponse {
  query: string;
  took_ms: number;
  groups: {
    posts: PostHit[];
    profiles: ProfileHit[];
    events: EventHit[];
    archive: ArchiveHit[];
    marketplace: MarketplaceHit[];
    chat: ChatHit[];
  };
}

type GroupKey = 'posts' | 'profiles' | 'events' | 'archive' | 'marketplace' | 'chat';

const GROUP_LABELS: Record<GroupKey, string> = {
  posts: 'Posts',
  profiles: 'People',
  events: 'Events',
  archive: 'Archive',
  marketplace: 'Marketplace',
  chat: 'Chat',
};

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

export default function SearchScreen() {
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<SearchResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searched, setSearched] = useState(false);
  const debounceRef = useRef<number | null>(null);

  const runSearch = useCallback(async (q: string) => {
    const trimmed = q.trim();
    if (trimmed.length < 2) {
      setResults(null);
      setSearched(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const res = await api<SearchResponse>(`/api/search?q=${encodeURIComponent(trimmed)}`);
      setResults(res);
      setSearched(true);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Search failed');
    } finally {
      setLoading(false);
    }
  }, []);

  const handleChange = (value: string) => {
    setQuery(value);
    clearTimeout(debounceRef.current ?? undefined);
    debounceRef.current = setTimeout(() => runSearch(value), 400);
  };

  const totalHits = results
    ? Object.values(results.groups).reduce((a, g) => a + g.length, 0)
    : 0;

  const groupCount = (key: GroupKey) => (results?.groups[key] || []).length;

  return (
    <div className="screen search-screen">
      <div className="search-header">
        <h1 className="search-title">Search</h1>
        <p className="search-subtitle">Cross-lexicon search across posts, people, events, archives, marketplace, and chat.</p>
      </div>

      <div className="search-input-row">
        <input
          className="input-field search-input"
          type="search"
          placeholder="Search the open web..."
          value={query}
          onChange={e => handleChange(e.target.value)}
          autoFocus
        />
        {loading && <span className="search-spinner">Searching...</span>}
      </div>

      {error && <div className="search-error">{error}</div>}

      {!loading && !error && searched && results && totalHits === 0 && (
        <div className="search-empty">
          <p>No results for "{results.query}".</p>
        </div>
      )}

      {!loading && !error && results && totalHits > 0 && (
        <div className="search-results">
          <div className="search-summary">
            {totalHits} result{totalHits !== 1 ? 's' : ''} in {results.took_ms}ms
          </div>

          {(Object.keys(GROUP_LABELS) as GroupKey[]).map(key => {
            const items = results.groups[key];
            if (items.length === 0) return null;
            return (
              <div key={key} className="search-group">
                <h2 className="search-group-title">
                  {GROUP_LABELS[key]} <span className="search-group-count">{items.length}</span>
                </h2>
                <div className="search-group-list">
                  {key === 'profiles' && (items as ProfileHit[]).map(hit => (
                    <a key={hit.did} href={`/@${hit.handle}`} className="search-result-card">
                      {hit.avatar_url && <img src={hit.avatar_url} alt="" className="search-result-avatar" />}
                      <div className="search-result-body">
                        <div className="search-result-title">{hit.display_name || hit.handle}</div>
                        <div className="search-result-sub">@{hit.handle}</div>
                        {hit.description && <p className="search-result-desc">{hit.description}</p>}
                      </div>
                    </a>
                  ))}
                  {key === 'posts' && (items as PostHit[]).map(hit => (
                    <div key={hit.uri} className="search-result-card">
                      <div className="search-result-body">
                        <div className="search-result-title">{hit.author_display_name || hit.author_handle}</div>
                        <div className="search-result-sub">@{hit.author_handle} · {new Date(hit.created_at).toLocaleDateString()}</div>
                        <p className="search-result-desc">{hit.text}</p>
                      </div>
                    </div>
                  ))}
                  {key === 'events' && (items as EventHit[]).map(hit => (
                    <div key={hit.uri} className="search-result-card">
                      <div className="search-result-body">
                        <div className="search-result-title">📅 {hit.title}</div>
                        <div className="search-result-sub">
                          {new Date(hit.start_time).toLocaleDateString()}
                          {hit.location && typeof hit.location === 'object' && 'name' in hit.location && hit.location.name ? ` · ${hit.location.name}` : ''}
                        </div>
                        {hit.description && <p className="search-result-desc">{hit.description}</p>}
                      </div>
                    </div>
                  ))}
                  {key === 'archive' && (items as ArchiveHit[]).map(hit => (
                    <div key={hit.uri} className="search-result-card">
                      <div className="search-result-body">
                        <div className="search-result-title">📦 {hit.source_platform} archive</div>
                        <div className="search-result-sub">@{hit.author_handle}</div>
                        {hit.text && <p className="search-result-desc">{hit.text}</p>}
                      </div>
                    </div>
                  ))}
                  {key === 'marketplace' && (items as MarketplaceHit[]).map(hit => (
                    <div key={hit.uri} className="search-result-card">
                      <div className="search-result-body">
                        <div className="search-result-title">🔁 {hit.title}</div>
                        <div className="search-result-sub">
                          {hit.price ? `💰 ${hit.price}` : 'Free / Trade'}
                          {hit.category ? ` · ${hit.category}` : ''}
                        </div>
                        {hit.description && <p className="search-result-desc">{hit.description}</p>}
                      </div>
                    </div>
                  ))}
                  {key === 'chat' && (items as ChatHit[]).map(hit => (
                    <div key={hit.uri} className="search-result-card">
                      <div className="search-result-body">
                        <div className="search-result-title">💬 {hit.author_handle}</div>
                        <div className="search-result-sub">{new Date(hit.created_at).toLocaleDateString()}</div>
                        <p className="search-result-desc">{hit.content}</p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
