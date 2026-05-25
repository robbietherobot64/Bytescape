import { useState } from 'react';
import type { NewPostData } from '../utils/api';

const API = 'http://localhost:8080';

interface ComposerModalProps {
  onClose: () => void;
  onPost: (post: NewPostData) => void;
}

export default function ComposerModal({ onClose, onPost }: ComposerModalProps) {
  const [content, setContent] = useState('');
  const [visibility, setVisibility] = useState<'public' | 'followers' | 'friends'>('public');
  const [selectedPlatforms, setSelectedPlatforms] = useState<string[]>(['bluesky', 'mastodon']);
  const [mediaFiles, setMediaFiles] = useState<File[]>([]);
  const [charCount, setCharCount] = useState(0);
  const [submitting, setSubmitting] = useState(false);
  const maxChars = 300;

  const handleSubmit = async () => {
    if (!content.trim() && mediaFiles.length === 0) return;
    if (charCount > maxChars) return;

    setSubmitting(true);
    try {
      const token = localStorage.getItem('bytescape_token');

      const mediaUrls: string[] = [];
      for (const file of mediaFiles) {
        const formData = new FormData();
        formData.append('file', file);
        const res = await fetch(`${API}/api/media/upload`, {
          method: 'POST',
          headers: { Authorization: `Bearer ${token}` },
          body: formData,
        });
        if (res.ok) {
          const data = await res.json();
          mediaUrls.push(data.url);
        }
      }

      const res = await fetch(`${API}/api/posts/create`, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({
          content: content.trim(),
          visibility,
          platforms: selectedPlatforms,
          media_urls: mediaUrls,
        }),
      });

      if (res.ok) {
        const created = await res.json();
        onClose();
        onPost(created);
      }
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="composer-modal-overlay" onClick={onClose}>
      <div className="composer-modal" onClick={e => e.stopPropagation()}>
        <header className="composer-header">
          <h3>Compose Post</h3>
          <button onClick={onClose} className="composer-close">&times;</button>
        </header>

        <textarea
          className="composer-textarea"
          placeholder="What's on your mind?"
          value={content}
          onChange={e => {
            setContent(e.target.value);
            setCharCount(e.target.value.length);
          }}
          rows={5}
          disabled={submitting}
        />

        <div className="composer-meta">
          <span className={`char-count ${charCount > maxChars ? 'over-limit' : ''}`}>
            {charCount}/{maxChars}
          </span>
        </div>

        {mediaFiles.length > 0 && (
          <div className="composer-media-preview">
            {mediaFiles.map((file, i) => (
              <div key={i} className="media-thumb">
                {file.type.startsWith('image/') ? (
                  <img src={URL.createObjectURL(file)} alt="" />
                ) : (
                  <video src={URL.createObjectURL(file)} controls />
                )}
                <button
                  className="media-remove"
                  onClick={() => setMediaFiles(prev => prev.filter((_, idx) => idx !== i))}
                >
                  &times;
                </button>
              </div>
            ))}
          </div>
        )}

        <div className="composer-platforms">
          <label>Post to:</label>
          {['bluesky', 'mastodon'].map(platform => (
            <label key={platform} className="platform-checkbox">
              <input
                type="checkbox"
                checked={selectedPlatforms.includes(platform)}
                onChange={e => {
                  if (e.target.checked) {
                    setSelectedPlatforms(prev => [...prev, platform]);
                  } else {
                    setSelectedPlatforms(prev => prev.filter(p => p !== platform));
                  }
                }}
              />
              {platform}
            </label>
          ))}
        </div>

        <div className="composer-visibility">
          <label>Visibility:</label>
          <select
            value={visibility}
            onChange={e => setVisibility(e.target.value as any)}
            disabled={submitting}
          >
            <option value="public">Public</option>
            <option value="followers">Followers only</option>
            <option value="friends">Friends (mutual follows)</option>
          </select>
        </div>

        <div className="composer-actions">
          <input
            type="file"
            accept="image/*,video/*"
            multiple
            onChange={e => {
              if (e.target.files) {
                setMediaFiles(prev => [...prev, ...Array.from(e.target.files!)]);
              }
            }}
            style={{ display: 'none' }}
            id="composer-media-input"
          />
          <label htmlFor="composer-media-input" className="btn btn-secondary">
            &#x1F4CE; Media
          </label>

          <button
            className="btn btn-primary"
            onClick={handleSubmit}
            disabled={submitting || (!content.trim() && mediaFiles.length === 0) || charCount > maxChars}
          >
            {submitting ? 'Posting...' : 'Post'}
          </button>
        </div>
      </div>
    </div>
  );
}
