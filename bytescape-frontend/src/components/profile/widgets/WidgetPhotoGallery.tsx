import { useState, useEffect } from 'react';
import type { Widget } from '../../../utils/api';
import { profileApi } from '../../../utils/api';

interface Props {
  widget: Widget;
  username: string;
  editing: boolean;
  onDataChange?: (data: Record<string, unknown>) => void;
}

interface GalleryImage {
  src: string;
  alt: string;
  postUri: string;
}

function extractImagesFromFeed(feedItems: any[]): GalleryImage[] {
  const images: GalleryImage[] = [];
  for (const item of feedItems) {
    const embeds = item.embeds;
    if (!embeds) continue;

    // Standard Bluesky image embed
    if (embeds.images && Array.isArray(embeds.images)) {
      for (const img of embeds.images) {
        const src = img.fullsize || img.thumb;
        if (src) images.push({ src, alt: img.alt || '', postUri: item.uri });
      }
    }
    // External embed with thumb
    if (embeds.external?.thumb) {
      images.push({ src: embeds.external.thumb, alt: embeds.external.title || '', postUri: item.uri });
    }
    // Record with media (quote post with images)
    if (embeds.record?.embeds?.images) {
      for (const img of embeds.record.embeds.images) {
        const src = img.fullsize || img.thumb;
        if (src) images.push({ src, alt: img.alt || '', postUri: item.uri });
      }
    }
    // bytescape embed with images array (direct upload)
    if (embeds.bytescape?.images && Array.isArray(embeds.bytescape.images)) {
      for (const img of embeds.bytescape.images) {
        if (img.url) images.push({ src: img.url, alt: img.alt || '', postUri: item.uri });
      }
    }
  }
  return images;
}

export default function WidgetPhotoGallery({ widget, username, editing, onDataChange }: Props) {
  const [images, setImages] = useState<GalleryImage[]>([]);
  const [lightboxIdx, setLightboxIdx] = useState<number | null>(null);
  const staticPhotos = (widget.data?.photos as string[]) || [];

  useEffect(() => {
    if (!username) return;
    let cancelled = false;
    profileApi.feed(username, 50, 0).then(data => {
      if (cancelled) return;
      const feedItems = data.items || [];
      const extracted = extractImagesFromFeed(feedItems);
      setImages(extracted);
    }).catch(() => {});
    return () => { cancelled = true; };
  }, [username]);

  // Merge static photos (uploaded via edit) with dynamic feed images
  const allImages: GalleryImage[] = [
    ...staticPhotos.map((src, i) => ({ src, alt: '', postUri: `static_${i}` })),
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
        {allImages.map((img, idx) => (
          <img
            key={`${img.postUri}_${idx}`}
            src={img.src}
            alt={img.alt}
            onClick={() => setLightboxIdx(idx)}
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
