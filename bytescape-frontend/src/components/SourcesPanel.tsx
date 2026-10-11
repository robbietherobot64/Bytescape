import { useState } from 'react';
import type { Subscription } from '../utils/api';

interface Props {
  subscriptions: Subscription[];
  rssSubscriptions: Array<{ id?: string; source_id?: string; title?: string; url?: string }>;
  onOpenSource: (key: string, label: string) => void;
  onSearch: (query: string) => void;
  onAdd: (query: string) => void;
}

// Followed-sources panel: the one-tap replacement for the removed category
// sidebar (feed-refocus). Lists the user's subscribed sources; tapping one
// opens its source view. Search/add relocated here.
export default function SourcesPanel({ subscriptions, rssSubscriptions, onOpenSource, onSearch, onAdd }: Props) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');

  const sourceKeyOf = (s: Subscription): string => {
    if (s.category === 'hashtags') return `hashtag:${s.source_id.replace('#', '').replace(/^mastodon:/, '')}`;
    if (s.category === 'feeds') {
      if (s.source_id.startsWith('at://')) return `feed:${s.source_id}`;
      return `hashtag:${s.source_id.replace('#', '').replace(/^mastodon:/, '').split(/[\s,]+/)[0]}`;
    }
    return 'follows:all';
  };

  return (
    <div style={{ position: 'relative' }}>
      <button
        className="btn feed-sources-btn"
        onClick={() => setOpen((v) => !v)}
        title="Your followed sources"
        style={{
          background: open ? 'var(--accent)' : 'transparent',
          color: open ? '#000' : 'var(--text-muted)',
          border: '1px solid var(--border-color)', borderRadius: 999,
          padding: '3px 12px', fontSize: 12, cursor: 'pointer',
        }}
      >
        📚 Sources {open ? '▴' : '▾'}
      </button>
      {open && (
        <div
          className="sources-panel"
          style={{
            position: 'absolute', top: '110%', left: 0, zIndex: 600,
            width: 300, maxHeight: 420, overflowY: 'auto',
            background: 'var(--bg-secondary, #111)', border: '1px solid var(--border-color)',
            borderRadius: 8, padding: 10, boxShadow: '0 8px 24px rgba(0,0,0,0.5)',
          }}
        >
          <div style={{ display: 'flex', gap: 6, marginBottom: 10 }}>
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && query.trim()) {
                  onSearch(query.trim());
                }
              }}
              placeholder="Search or add a #tag…"
              style={{
                flex: 1, background: 'var(--surface)', color: 'var(--text)',
                border: '1px solid var(--border-color)', borderRadius: 6,
                padding: '6px 8px', fontSize: 12,
              }}
            />
            <button
              className="btn"
              onClick={() => {
                if (query.trim()) {
                  onAdd(query.trim());
                  setQuery('');
                }
              }}
              style={{ fontSize: 11, padding: '4px 10px' }}
            >
              + Add
            </button>
          </div>

          <button
            onClick={() => { onOpenSource('follows:all', 'Following'); setOpen(false); }}
            style={rowStyle}
          >
            🦋 Following
          </button>

          {subscriptions.length === 0 && rssSubscriptions.length === 0 && (
            <div style={{ color: 'var(--text-muted)', fontSize: 12, padding: '8px 4px' }}>
              No sources yet — add a #tag above, or pick interests from Home.
            </div>
          )}

          {subscriptions.map((s) => {
            const key = sourceKeyOf(s);
            return (
              <button key={`${key}:${s.source_id}`} onClick={() => { onOpenSource(key, s.source_id); setOpen(false); }} style={rowStyle}>
                {key.startsWith('hashtag:') ? '# ' : '🔹 '}{s.source_id}
              </button>
            );
          })}
          {rssSubscriptions.map((r, i) => (
            <div key={`rss-${i}`} style={{ ...rowStyle, cursor: 'default', opacity: 0.6 }}>
              📡 {r.title || r.url || 'RSS feed'}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

const rowStyle: React.CSSProperties = {
  display: 'block', width: '100%', textAlign: 'left',
  background: 'none', border: 'none', color: 'var(--text)',
  padding: '7px 8px', fontSize: 12, cursor: 'pointer', borderRadius: 6,
};
