import { useEffect, useState } from 'react';
import { VaultFile } from '../../types';

const INITIAL_MEDIA_RENDER_COUNT = 60;
const MEDIA_RENDER_PAGE_SIZE = 60;

interface MediaGalleryProps {
    mediaFiles: VaultFile[];
    mediaThumbs: Record<string, string>;
    mediaLoading: boolean;
    onOpenLightbox: (file: VaultFile) => void;
}

export function MediaGallery({ mediaFiles, mediaThumbs, mediaLoading, onOpenLightbox }: MediaGalleryProps) {
    const [visibleCount, setVisibleCount] = useState(INITIAL_MEDIA_RENDER_COUNT);

    useEffect(() => {
        setVisibleCount(INITIAL_MEDIA_RENDER_COUNT);
    }, [mediaFiles]);

    const visibleFiles = mediaFiles.slice(0, visibleCount);
    const hasMore = visibleCount < mediaFiles.length;

    return (
        <div>
            <div className="profile-section-header">
                <span className="profile-section-header-emoji">🖼️</span> Media
            </div>

            {mediaLoading && <div className="profile-empty"><div className="profile-empty-icon">⏳</div><p className="profile-empty-text">Loading media...</p></div>}

            {!mediaLoading && mediaFiles.length === 0 && (
                <div className="profile-empty"><div className="profile-empty-icon">🖼️</div><p className="profile-empty-text">No media files yet.</p></div>
            )}

            <div className="profile-media-grid">
                {visibleFiles.map(file => (
                    <div key={file.id} className="profile-media-item" onClick={() => onOpenLightbox(file)}>
                        {mediaThumbs[file.id] ? (
                            <img
                                src={mediaThumbs[file.id]}
                                alt={file.name}
                                loading="lazy"
                            />
                        ) : (
                            <div className="profile-media-placeholder">
                                {file.kind === 'Video' ? '🎬' : '🖼️'}
                            </div>
                        )}
                    </div>
                ))}
            </div>

            {!mediaLoading && hasMore && (
                <div className="profile-load-more">
                    <button
                        className="profile-load-more-btn"
                        onClick={() => setVisibleCount((count) => Math.min(count + MEDIA_RENDER_PAGE_SIZE, mediaFiles.length))}
                    >
                        Load More Media ({visibleFiles.length} / {mediaFiles.length})
                    </button>
                </div>
            )}
        </div>
    );
}
