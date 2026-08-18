import { useState, useEffect } from 'react';
import type { Widget } from '../../../utils/api';
import { profileApi } from '../../../utils/api';

interface Props {
  widget: Widget;
  username: string;
  editing: boolean;
  profile?: { did?: string | null };
  onDataChange?: (data: Record<string, unknown>) => void;
}

interface GalleryImage {
  src: string;
  alt: string;
  key: string;
}

/**
 * Fetch images directly from the public Bluesky AppView (same source as
 * cached_live_bluesky_feed). The profile feed endpoint strips embeds to
 * bytescape-only metadata, so the gallery must hit the AppView directly.
 */
async function fetchAppViewImages(did: string, limit = 50): Promise<GalleryImage[]> {
  try {
    const resp = await fetch(
      `https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=${encodeURIComponent(did)}&limit=${limit}&filter=posts_no_replies`
    );
    if (!resp.ok) return [];
    const data = await resp.json();
    const images: GalleryImage[] = [];
    for (const item of data.feed || []) {
      const post = item.post;
      const embed = post?.embed;
      if (!embed) continue;
      const typ = embed.$type || '';
      if (typ.includes('images') && embed.images) {
        for (const img of embed.images) {
          const src = img.fullsize || img.thumb;
          if (src) images.push({ src, alt: img.alt || '', key: `${post.uri}_${images.length}` });
        }
      }
      if (typ.includes('external') && embed.external?.thumb) {
        images.push({ src: embed.external.thumb, alt: embed.external.title || '', key: `${post.uri}_ext` });
      }
      if (typ.includes('recordWithMedia') && embed.media) {
        const media = embed.media;
        const mediaTyp = media.$type || '';
        if (mediaTyp.includes('images') && media.images) {
          for (const img of media.images) {
            const src = img.fullsize || img.thumb;
            if (src) images.push({ src, alt: img.alt || '', key: `${post.uri}_rwm_${images.length}` });
          }
        }
      }
    }
    return images;
  } catch {
    return [];
  }
}

export default function WidgetPhotoGallery({ widget, username, editing, profile, onDataChange }: Props) {
  const [images, setImages] = useState<GalleryImage[]>([]);
  const [lightboxIdx, setLightboxIdx] = useState<number | null>(null);
  const staticPhotos = (widget.data?.photos as string[]) || [];

  useEffect(() => {
    const did = profile?.did;
    if (!did || !did.startsWith('did:')) return;
    let cancelled = false;
    fetchAppViewImages(did).then(imgs => {
      if (!cancelled) setImages(imgs);
    });
    return () => { cancelled = true; };
  }, [profile?.did]);

  // Merge static photos (uploaded via edit) with dynamic AppView images
  const allImages: GalleryImage[] = [
    ...staticPhotos.map((src, i) => ({ src, alt: '', key: `static_${i}` })),
    ...images,
  ];

  const handleAddPhoto = () => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/*';
    input.onchange = (e) => {
      const file = (e.target as HTMLInputElement).files?.[0];
      if (!file) return;
      const reader = new FileReader();
      reader.onload = (ev) => {
        const dataUrl = ev.target?.result as string;
        onDataChange?.({ ...widget.data, photos: [...staticPhotos, dataUrl] });
      };
      reader.readAsDataURL(file);
    };
    input.click();
  };

  const handleRemovePhoto = (idx: number) => {
    const updated = staticPhotos.filter((_, i) => i !== idx);
    onDataChange?.({ ...widget.data, photos: updated });
  };

  if (editing) {
    return (
      <div className="widget-gallery">
        <div className="widget-gallery-grid" style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(100px, 1fr))', gap: '8px' }}>
          {staticPhotos.map((photo, idx) => (
            <div key={idx} style={{ position: 'relative' }}>
              <img src={photo} alt="" style={{ width: '100%', height: '100px', objectFit: 'cover', border: '1px solid var(--border-dim)' }} />
              <button
                onClick={() => handleRemovePhoto(idx)}
                style={{ position: 'absolute', top: '2px', right: '2px', background: 'rgba(0,0,0,0.7)', color: '#fff', border: 'none', cursor: 'pointer', fontSize: '14px', padding: '2px 6px', borderRadius: '2px' }}
              >
                ×
              </button>
            </div>
          ))}
        </div>
        <button className="btn" style={{ marginTop: '8px', fontSize: '12px', padding: '6px 12px' }} onClick={handleAddPhoto}>
          + Add Photo
        </button>
      </div>
    );
  }

  if (allImages.length === 0) {
    return <div style={{ color: 'var(--text-muted)', fontStyle: 'italic', fontSize: '13px', padding: '8px 0' }}>No photos yet</div>;
  }

  return (
    <div className="widget-gallery">
      <div className="widget-gallery-grid" style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(120px, 1fr))', gap: '8px' }}>
        {allImages.map((img) => (
          <img
            key={img.key}
            src={img.src}
            alt={img.alt}
            onClick={() => setLightboxIdx(allImages.indexOf(img))}
            style={{ width: '100%', height: '120px', objectFit: 'cover', cursor: 'pointer', border: '1px solid var(--border-dim)', transition: 'opacity 0.15s' }}
          />
        ))}
      </div>

      {lightboxIdx !== null && (
        <div className="lightbox" onClick={() => setLightboxIdx(null)}>
          <button className="lightbox-close" onClick={() => setLightboxIdx(null)}>×</button>
          <img src={allImages[lightboxIdx].src} alt={allImages[lightboxIdx].alt} className="lightbox-img" onClick={e => e.stopPropagation()} />
          <div className="lightbox-nav">
            <button onClick={(e) => { e.stopPropagation(); setLightboxIdx(lightboxIdx > 0 ? lightboxIdx - 1 : allImages.length - 1); }}>←</button>
            <span>{lightboxIdx + 1} / {allImages.length}</span>
            <button onClick={(e) => { e.stopPropagation(); setLightboxIdx(lightboxIdx < allImages.length - 1 ? lightboxIdx + 1 : 0); }}>→</button>
          </div>
        </div>
      )}
    </div>
  );
}
