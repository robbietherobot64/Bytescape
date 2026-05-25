# Sprint 22b — Post Composer (Frontend)

## Target Scope
`bytescape-frontend` — Composer UI (floating button + modal overlay)

## Background

Bytescape currently has no way for users to create posts. The user wants a composer that opens as a modal overlay when clicking a floating FAB button in the feed.

## Required Changes

### 1. Add floating compose button to FeedScreen

In `bytescape-frontend/src/screens/FeedScreen.tsx`:

```tsx
const [composerOpen, setComposerOpen] = useState(false);

{/* Floating action button */}
<button 
  className="composer-fab"
  onClick={() => setComposerOpen(true)}
  aria-label="Compose post"
>
  <span className="composer-fab-icon">+</span>
</button>

{/* Composer modal */}
{composerOpen && (
  <ComposerModal
    onClose={() => setComposerOpen(false)}
    onPost={handleNewPost}
  />
)}
```

Add CSS for `.composer-fab` (fixed position, bottom-right, circular, primary color).

### 2. Create `ComposerModal` component

New file: `bytescape-frontend/src/components/ComposerModal.tsx`

```tsx
interface ComposerModalProps {
  onClose: () => void;
  onPost: (post: NewPostData) => void;
}

interface NewPostData {
  content: string;
  visibility: 'public' | 'followers' | 'friends';
  platforms: string[];       // ['bluesky', 'mastodon']
  mediaFiles: File[];
}

export default function ComposerModal({ onClose, onPost }: ComposerModalProps) {
  const [content, setContent] = useState('');
  const [visibility, setVisibility] = useState<'public' | 'followers' | 'friends'>('public');
  const [selectedPlatforms, setSelectedPlatforms] = useState<string[]>(['bluesky', 'mastodon']);
  const [mediaFiles, setMediaFiles] = useState<File[]>([]);
  const [charCount, setCharCount] = useState(0);
  const [submitting, setSubmitting] = useState(false);
  const maxChars = 300; // Bluesky limit

  const handleSubmit = async () => {
    if (!content.trim() && mediaFiles.length === 0) return;
    if (charCount > maxChars) return;
    
    setSubmitting(true);
    try {
      // 1. Upload media first (if any)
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

      // 2. Create post
      const res = await fetch(`${API}/api/posts/create`, {
        method: 'POST',
        headers: { 
          'Content-Type': 'application/json', 
          Authorization: `Bearer ${token}` 
        },
        body: JSON.stringify({
          content: content.trim(),
          visibility,
          platforms: selectedPlatforms,
          media_urls: mediaUrls,
        }),
      });

      if (res.ok) {
        onClose();
        onPost(await res.json());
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
          <button onClick={onClose} className="composer-close">×</button>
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

        {/* Media preview */}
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
                  ×
                </button>
              </div>
            ))}
          </div>
        )}

        {/* Platform selection */}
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

        {/* Visibility */}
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

        {/* Action bar */}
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
            📎 Media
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
```

### 3. Wire into FeedScreen

In `FeedScreen.tsx`:
- Import `ComposerModal`
- Add FAB button
- When `onPost` fires, prepend the new post to the feed items list (optimistic update)

### 4. Add styles

In `bytescape-frontend/src/styles.css`:

```css
.composer-fab {
  position: fixed;
  bottom: 24px;
  right: 24px;
  width: 56px;
  height: 56px;
  border-radius: 50%;
  background: var(--primary);
  color: #fff;
  border: none;
  font-size: 24px;
  cursor: pointer;
  box-shadow: 0 4px 12px rgba(0,0,0,0.3);
  z-index: 100;
}

.composer-modal-overlay {
  position: fixed;
  top: 0; left: 0; right: 0; bottom: 0;
  background: rgba(0,0,0,0.5);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 200;
}

.composer-modal {
  background: var(--bg);
  border-radius: 12px;
  padding: 24px;
  width: 90%;
  max-width: 600px;
  max-height: 90vh;
  overflow-y: auto;
}

.composer-textarea {
  width: 100%;
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 12px;
  background: var(--bg);
  color: var(--text);
  resize: vertical;
  font-family: inherit;
}

.composer-media-preview {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  margin: 12px 0;
}

.media-thumb {
  position: relative;
  width: 100px;
  height: 100px;
}

.media-thumb img, .media-thumb video {
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: 8px;
}

.media-remove {
  position: absolute;
  top: -8px;
  right: -8px;
  background: #ff4444;
  color: #fff;
  border: none;
  border-radius: 50%;
  width: 24px;
  height: 24px;
  cursor: pointer;
}

.char-count { font-size: 12px; color: var(--text-muted); }
.char-count.over-limit { color: #ff4444; }
```

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-frontend/src/components/ComposerModal.tsx` | NEW — full composer modal component |
| `bytescape-frontend/src/screens/FeedScreen.tsx` | Add FAB + ComposerModal integration |
| `bytescape-frontend/src/styles.css` | Add composer styles |
| `bytescape-frontend/src/utils/api.ts` | Add `NewPostData` interface |

## Verification

1. `npx tsc --noEmit` ✅
2. Open feed → see floating + button
3. Click + → modal opens
4. Type text → character count updates
5. Select/deselect platforms → checkboxes work
6. Attach image → preview appears
7. Click Post → modal closes, new post appears at top of feed
8. Check bsky.app / Mastodon → post appears there too

## Boundaries (What NOT to do)

- **Do NOT** add emoji picker (out of scope)
- **Do NOT** add mention/hashtag typeahead (basic @ and # only, no autocomplete)
- **Do NOT** add poll UI
- **Do NOT** add scheduled post UI
- **Do NOT** add quote post UI
- **Do NOT** add reply/threading UI
- **Do NOT** add custom circles UI
- **Do NOT** add "go live" / camera recording UI

## Post-Sprint Handoff

Update `ROADMAP.md`:
```markdown
| Post composer (frontend) | Floating FAB, modal overlay, text, media, platform selection, visibility |
```
