import { useState, useEffect, useCallback } from 'react';
import { vaultApi, VaultPost } from '../utils/api';

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

function blobUrl(cid: string): string {
  return `${API}/api/blobs/${encodeURIComponent(cid)}`;
}

export default function VaultScreen() {
  const [posts, setPosts] = useState<VaultPost[]>([]);
  const [loading, setLoading] = useState(true);
  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);

  useEffect(() => {
    loadVault();
  }, []);

  const loadVault = async () => {
    try {
      const d = await vaultApi.list(50);
      setPosts(d.posts || []);
    } catch {
      // silent
    } finally {
      setLoading(false);
    }
  };

  const openLightbox = useCallback((index: number) => {
    setLightboxIndex(index);
  }, []);

  const closeLightbox = useCallback(() => {
    setLightboxIndex(null);
  }, []);

  const prevLightbox = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    setLightboxIndex(prev => prev !== null ? (prev - 1 + posts.length) % posts.length : null);
  }, [posts.length]);

  const nextLightbox = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    setLightboxIndex(prev => prev !== null ? (prev + 1) % posts.length : null);
  }, [posts.length]);

  if (loading) {
    return <div className="screen vault-screen"><p className="vault-loading">Loading vault...</p></div>;
  }

  const mediaPosts = posts.filter(p => p.media.length > 0);

  return (
    <div className="screen vault-screen">
      <div className="vault-header">
        <h1 className="vault-title">Vault</h1>
        <span className="vault-count">{posts.length} post{posts.length !== 1 ? 's' : ''}</span>
      </div>

      {posts.length === 0 ? (
        <div className="vault-empty">
          <p>No imported posts yet. Import a Facebook, Instagram, or Threads archive to see your history here.</p>
        </div>
      ) : (
        <div className="vault-grid">
          {mediaPosts.map((post, i) => (
            <div
              key={post.uri}
              className="vault-item"
              onClick={() => openLightbox(i)}
            >
              {post.media.length > 0 ? (
                <img
                  src={blobUrl(post.media[0])}
                  alt={post.content_text || ''}
                  className="vault-item-img"
                  loading="lazy"
                />
              ) : (
                <div className="vault-item-icon">
                  <span className="vault-mime-badge">TEXT</span>
                </div>
              )}
            </div>
          ))}
        </div>
      )}

      {lightboxIndex !== null && mediaPosts[lightboxIndex] && (
        <div className="vault-lightbox" onClick={closeLightbox}>
          <button className="vault-lightbox-close" onClick={closeLightbox}>×</button>
          {mediaPosts.length > 1 && (
            <div className="vault-lightbox-nav">
              <button className="vault-lightbox-nav-btn" onClick={prevLightbox}>‹</button>
              <span className="vault-lightbox-counter">{lightboxIndex + 1} / {mediaPosts.length}</span>
              <button className="vault-lightbox-nav-btn" onClick={nextLightbox}>›</button>
            </div>
          )}
          <img
            src={blobUrl(mediaPosts[lightboxIndex].media[0])}
            alt={mediaPosts[lightboxIndex].content_text || ''}
            className="vault-lightbox-img"
          />
        </div>
      )}
    </div>
  );
}
