import { useState, useEffect, useRef } from 'react';
import { feedApi, subscriptionApi, type FeedPost } from '../utils/api';

export interface CategoryItem {
  id: string;
  label: string;
  enabled: boolean;
  source_type: string; // 'hashtag', 'feed', 'follows', 'rss', 'subscription'
  source_id: string;   // the ID to pass to /api/feed/sources
  avatar?: string;     // optional avatar URL for follows
}

export interface Category {
  id: string;
  label: string;
  icon: string;
  expanded: boolean;
  items: CategoryItem[];
  searchPlaceholder?: string;
}

interface Props {
  categories: Category[];
  onToggleExpand: (id: string) => void;
  onToggleItem: (categoryId: string, itemId: string) => void;
  onDelete: (categoryId: string, itemId: string) => void;
  onSearch: (categoryId: string, query: string) => Promise<any[]>;
  onAddSource: (categoryId: string, source: any) => void;
  activeFilters: Set<string>; // set of source_id values currently filtering
}

export default function CategorySidebar({ categories, onToggleExpand, onToggleItem, onDelete, onSearch, onAddSource, activeFilters }: Props) {
  const [searchTexts, setSearchTexts] = useState<Record<string, string>>({});
  const [searchResults, setSearchResults] = useState<Record<string, any[]>>({});
  const [searching, setSearching] = useState<Record<string, boolean>>({});
  const [deleteTarget, setDeleteTarget] = useState<{ catId: string; item: CategoryItem } | null>(null);
  const [mobileOpen, setMobileOpen] = useState(false);
  const debounceRef = useRef<Record<string, ReturnType<typeof setTimeout>>>({});

  useEffect(() => {
    const handler = () => setMobileOpen(true);
    window.addEventListener('bytescape:openSidebar', handler);
    return () => window.removeEventListener('bytescape:openSidebar', handler);
  }, []);

  const handleSearch = (catId: string, text: string) => {
    setSearchTexts(prev => ({ ...prev, [catId]: text }));
    if (debounceRef.current[catId]) clearTimeout(debounceRef.current[catId]);
    if (text.trim().length < 2) {
      setSearchResults(prev => ({ ...prev, [catId]: [] }));
      return;
    }
    debounceRef.current[catId] = setTimeout(async () => {
      setSearching(prev => ({ ...prev, [catId]: true }));
      try {
        const results = await onSearch(catId, text.trim());
        setSearchResults(prev => ({ ...prev, [catId]: results }));
      } catch (e) {
        console.warn('Search failed:', e);
      } finally {
        setSearching(prev => ({ ...prev, [catId]: false }));
      }
    }, 300);
  };

  const handleDeleteClick = (e: React.MouseEvent, catId: string, item: CategoryItem) => {
    e.stopPropagation();
    setDeleteTarget({ catId, item });
  };

  const confirmDelete = () => {
    if (deleteTarget) {
      onDelete(deleteTarget.catId, deleteTarget.item.id);
      setDeleteTarget(null);
    }
  };

  return (
    <>
      {/* Mobile hamburger button */}
      <button className="mobile-sidebar-toggle" onClick={() => setMobileOpen(true)}>
        ⊞
      </button>

      {/* Mobile overlay */}
      {mobileOpen && <div className="sidebar-overlay" onClick={() => setMobileOpen(false)} />}

      <div className={`sidebar-column ${mobileOpen ? 'mobile-open' : ''}`}>
        <div className="sidebar-header">
          <span className="sidebar-title">BYTESCAPE</span>
          {mobileOpen && (
            <button className="sidebar-close" onClick={() => setMobileOpen(false)}>✕</button>
          )}
        </div>

        <div className="sidebar-categories">
          {categories.map(cat => (
            <div key={cat.id} className="category-group">
              <div className="category-header" onClick={() => onToggleExpand(cat.id)}>
                <span className="category-icon">{cat.icon}</span>
                <span className="category-label">{cat.label}</span>
                <span className="category-count">{cat.items.length}</span>
                <span className={`category-arrow ${cat.expanded ? 'expanded' : ''}`}>▶</span>
              </div>
              {cat.expanded && (
                <div className="category-items">
                  {/* Per-category search bar */}
                  <div className="category-search">
                    <input
                      className="input-field category-search-input"
                      type="text"
                      placeholder={cat.id === 'rss' ? `> ${cat.searchPlaceholder || 'Enter URL'}...` : `> Search/add ${cat.searchPlaceholder || cat.label.toLowerCase()}...`}
                      value={searchTexts[cat.id] || ''}
                      onChange={e => handleSearch(cat.id, e.target.value)}
                    />
                    {searching[cat.id] && <span className="search-spinner">...</span>}
                  </div>

                  {/* Search results */}
                  {searchResults[cat.id] && searchResults[cat.id].length > 0 && (
                    <div className="search-results">
                      {searchResults[cat.id].map((result, i) => (
                        <div key={i} className="search-result-item" title={result.description || result.source_id || ''} onClick={() => onAddSource(cat.id, result)}>
                          {result.avatar && typeof result.avatar === 'string' && result.avatar.length > 0 && (
                          <img className="search-result-avatar" src={result.avatar} alt="" onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                        )}
                          <div className="search-result-main">
                            <span className="search-result-label">{result.label || result.handle || result.name || result.tag}</span>
                            {result.description && <span className="search-result-desc">{result.description.slice(0, 80)}</span>}
                          </div>
                          <span className="search-result-add" title="Add to your feed">+</span>
                        </div>
                      ))}
                    </div>
                  )}

                  {/* RSS URL paste hint */}
                  {cat.id === 'rss' && (!searchResults[cat.id] || searchResults[cat.id].length === 0) && (
                    <div className="category-empty">Enter an RSS feed URL above, then click + to subscribe.</div>
                  )}

                  {/* Existing items */}
                  {cat.items.length === 0 && (!searchResults[cat.id] || searchResults[cat.id].length === 0) ? (
                    <span className="category-empty">Nothing here yet. Search above to add some.</span>
                  ) : (
                    <div className="category-chips">
                      {cat.items.map(item => (
                        <span
                          key={item.id}
                          className={`chip ${activeFilters.has(item.source_id) ? 'selected' : ''}`}
                          onClick={() => onToggleItem(cat.id, item.id)}
                          title={item.label}
                        >
                          {item.avatar && (
                            <img className="chip-avatar" src={item.avatar} alt="" onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                          )}
                          <span className="chip-label">{item.label}</span>
                          <span
                            className="chip-x"
                            onClick={e => handleDeleteClick(e, cat.id, item)}
                          >×</span>
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>
      </div>

      {/* Delete confirmation popup */}
      {deleteTarget && (
        <div className="delete-confirm-overlay" onClick={() => setDeleteTarget(null)}>
          <div className="delete-confirm-popup" onClick={e => e.stopPropagation()}>
            <h3 className="delete-confirm-title">Delete this source?</h3>
            <p className="delete-confirm-name">"{deleteTarget.item.label}"</p>
            <p className="delete-confirm-warning">This will remove it from your feed. You can always add it again later.</p>
            <div className="delete-confirm-buttons">
              <button
                className="btn delete-confirm-cancel"
                onClick={() => setDeleteTarget(null)}
                autoFocus
              >Cancel</button>
              <button
                className="btn delete-confirm-delete"
                onClick={confirmDelete}
              >🔴 DELETE</button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}