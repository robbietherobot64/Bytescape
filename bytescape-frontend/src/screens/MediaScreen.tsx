import { useState, useEffect, useCallback } from 'react';
import { api } from '../utils/api';

interface MediaItem {
  id: string;
  post_uri: string;
  cid: string;
  source: string;
  media_type: string;
  url: string;
  thumb_url: string | null;
  alt: string | null;
  text: string | null;
  author_handle: string;
  created_at: string;
}

interface MediaResponse {
  items: MediaItem[];
  cursor: string | null;
}

const SOURCE_FILTERS = [
  { id: '', label: 'All Sources' },
  { id: 'bluesky', label: '🦋 Bluesky' },
  { id: 'facebook', label: '📘 Facebook' },
  { id: 'instagram', label: '📷 Instagram' },
  { id: 'threads', label: '🧵 Threads' },
];

const TYPE_FILTERS = [
  { id: '', label: 'All Types' },
  { id: 'image', label: '🖼️ Images' },
  { id: 'video', label: '🎬 Videos' },
];

export default function MediaScreen() {
  const [items, setItems] = useState<MediaItem[]>([]);
  const [source, setSource] = useState('');
  const [mediaType, setMediaType] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);

  const fetchMedia = useCallback(async (append: boolean) => {
    if (!append) setLoading(true);
    else setLoadingMore(true);
    setError(null);
    try {
      const params = new URLSearchParams();
      if (source) params.set('source', source);
      if (mediaType) params.set('media_type', mediaType);
      if (append && cursor) params.set('cursor', cursor);
      params.set('limit', '60');
      const res = await api<MediaResponse>(`/api/media?${params.toString()}`);
      if (append) {
        setItems(prev => [...prev, ...res.items]);
      } else {
        setItems(res.items);
      }
      setCursor(res.cursor);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to load media');
    } finally {
      setLoading(false);
      setLoadingMore(false);
    }
  }, [source, mediaType, cursor]);

  useEffect(() => {
    setCursor(null);
    setItems([]);
    fetchMedia(false);
  }, [source, mediaType]);

  const openLightbox = useCallback((index: number) => setLightboxIndex(index), []);
  const closeLightbox = useCallback(() => setLightboxIndex(null), []);
  const prevLightbox = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    setLightboxIndex(prev => prev !== null ? (prev - 1 + items.length) % items.length : null);
  }, [items.length]);
  const nextLightbox = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    setLightboxIndex(prev => prev !== null ? (prev + 1) % items.length : null);
  }, [items.length]);

  return (
    <div className="screen media-screen">
      <div className="media-header">
        <h1 className="media-title">Media</h1>
        <span className="media-count">{items.length} item{items.length !== 1 ? 's' : ''}</span>
      </div>

      <div className="media-filters">
        <div className="media-filter-group">
          {SOURCE_FILTERS.map(f => (
            <button
              key={f.id}
              className={`media-filter-btn ${source === f.id ? 'active' : ''}`}
              onClick={() => setSource(f.id)}
            >
              {f.label}
            </button>
          ))}
        </div>
        <div className="media-filter-group">
          {TYPE_FILTERS.map(f => (
            <button
              key={f.id}
              className={`media-filter-btn ${mediaType === f.id ? 'active' : ''}`}
              onClick={() => setMediaType(f.id)}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {loading ? (
        <div className="media-loading">Loading media...</div>
      ) : error ? (
        <div className="media-error">{error}</div>
      ) : items.length === 0 ? (
        <div className="media-empty">
          <p>No media yet. Import an archive or post images to see them here.</p>
        </div>
      ) : (
        <>
          <div className="media-grid">
            {items.map((item, i) => (
              <div
                key={item.id}
                className="media-grid-item"
                onClick={() => openLightbox(i)}
              >
                {item.media_type === 'video' ? (
                  <div className="media-grid-video">
                    <span className="media-grid-video-badge">🎬</span>
                    {item.thumb_url ? (
                      <img src={item.thumb_url} alt={item.alt || ''} className="media-grid-img" loading="lazy" />
                    ) : (
                      <div className="media-grid-fallback">▶</div>
                    )}
                  </div>
                ) : (
                  <img src={item.url} alt={item.alt || ''} className="media-grid-img" loading="lazy" />
                )}
                <div className="media-grid-overlay">
                  <span className="media-grid-source">{item.source}</span>
                </div>
              </div>
            ))}
          </div>
          {cursor && (
            <div className="media-load-more">
              <button className="btn" onClick={() => fetchMedia(true)} disabled={loadingMore}>
                {loadingMore ? 'Loading...' : 'Load more'}
              </button>
            </div>
          )}
        </>
      )}

      {lightboxIndex !== null && items[lightboxIndex] && (
        <div className="vault-lightbox" onClick={closeLightbox}>
          <button className="vault-lightbox-close" onClick={closeLightbox}>×</button>
          {items.length > 1 && (
            <div className="vault-lightbox-nav">
              <button className="vault-lightbox-nav-btn" onClick={prevLightbox}>‹</button>
              <span className="vault-lightbox-counter">{lightboxIndex + 1} / {items.length}</span>
              <button className="vault-lightbox-nav-btn" onClick={nextLightbox}>›</button>
            </div>
          )}
          {items[lightboxIndex].media_type === 'video' ? (
            <video src={items[lightboxIndex].url} controls className="vault-lightbox-img" />
          ) : (
            <img src={items[lightboxIndex].url} alt={items[lightboxIndex].alt || ''} className="vault-lightbox-img" />
          )}
          {items[lightboxIndex].text && (
            <p className="vault-lightbox-caption">{items[lightboxIndex].text}</p>
          )}
        </div>
      )}
    </div>
  );
}
