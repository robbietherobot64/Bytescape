import { useState, useEffect, useRef } from 'react';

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
  activeFilters: Set<string>; // set of source_id values currently filtering
  onGlobalSearch: (query: string, mode?: string) => Promise<any[]>;
  onGlobalAdd: (source: any) => void;
  selectedSources: Set<string>;
  onToggleSource: (category: string) => void;
}

export default function CategorySidebar({ categories, onToggleExpand, onToggleItem, onDelete, activeFilters, onGlobalSearch, onGlobalAdd, selectedSources, onToggleSource }: Props) {
  const [filterTexts, setFilterTexts] = useState<Record<string, string>>({});
  const [deleteTarget, setDeleteTarget] = useState<{ catId: string; item: CategoryItem } | null>(null);
  const [mobileOpen, setMobileOpen] = useState(false);

  // Global search state
  const [globalQuery, setGlobalQuery] = useState('');
  const [globalResults, setGlobalResults] = useState<any[]>([]);
  const [globalSearching, setGlobalSearching] = useState(false);
  const [searchMode, setSearchMode] = useState<string>('all'); // 'all', 'people', 'hashtags', 'feeds', 'communities'
  const globalDebounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const handler = () => setMobileOpen(true);
    window.addEventListener('bytescape:openSidebar', handler);
    return () => window.removeEventListener('bytescape:openSidebar', handler);
  }, []);

  // Click-outside dismiss + Escape key for global search results
  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      // Only dismiss if we have results showing and the click is outside the global search area
      if (globalResults.length > 0) {
        const globalSearch = document.querySelector('.global-search-wrapper');
        const globalResultsEl = document.querySelector('.global-search-results');
        if (globalSearch && !globalSearch.contains(target) &&
            globalResultsEl && !globalResultsEl.contains(target)) {
          setGlobalResults([]);
        }
      }
    };
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && globalResults.length > 0) {
        setGlobalResults([]);
        setGlobalQuery('');
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [globalResults.length]);

  const handleFilter = (catId: string, text: string) => {
    setFilterTexts(prev => ({ ...prev, [catId]: text }));
  };

  const handleGlobalSearchChange = (text: string) => {
    setGlobalQuery(text);
    // Smart # detection — compute mode locally (setSearchMode is async, can't rely on state in same handler)
    let searchText = text;
    let effectiveMode = 'all';
    if (text.startsWith('#')) {
      effectiveMode = 'hashtags';
      searchText = text.slice(1); // strip # for the actual search
    }
    setSearchMode(effectiveMode);
    if (globalDebounceRef.current) clearTimeout(globalDebounceRef.current);
    if (searchText.trim().length < 2) {
      setGlobalResults([]);
      return;
    }
    globalDebounceRef.current = setTimeout(async () => {
      setGlobalSearching(true);
      try {
        const results = await onGlobalSearch(searchText.trim(), effectiveMode);
        setGlobalResults(results);
      } catch (e) {
        console.warn('Global search failed:', e);
      } finally {
        setGlobalSearching(false);
      }
    }, 300);
  };

  const handleFilterModeClick = (mode: string) => {
    setSearchMode(mode);
    // Re-trigger search immediately if there's an active query
    if (globalQuery.trim().length >= 2) {
      if (globalDebounceRef.current) clearTimeout(globalDebounceRef.current);
      globalDebounceRef.current = setTimeout(async () => {
        setGlobalSearching(true);
        try {
          let searchText = globalQuery;
          if (searchText.startsWith('#')) searchText = searchText.slice(1);
          const results = await onGlobalSearch(searchText.trim(), mode);
          setGlobalResults(results);
        } catch (e) {
          console.warn('Global search failed:', e);
        } finally {
          setGlobalSearching(false);
        }
      }, 300);
    }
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
          <div className="global-search-wrapper">
            <input
              className="input-field global-search-input"
              type="text"
              placeholder="Search/add..."
              value={globalQuery}
              onChange={e => handleGlobalSearchChange(e.target.value)}
            />
            {globalSearching && <span className="search-spinner">...</span>}
            {globalQuery.length >= 2 && (
              <div className="global-search-filters">
                {[
                  { id: 'all', label: 'All' },
                  { id: 'people', label: 'People' },
                  { id: 'hashtags', label: 'Hashtags' },
                  { id: 'feeds', label: 'Feeds' },
                  { id: 'communities', label: 'Communities' },
                ].map(mode => (
                  <span
                    key={mode.id}
                    className={`search-filter-chip ${searchMode === mode.id ? 'active' : ''}`}
                    onClick={() => handleFilterModeClick(mode.id)}
                  >{mode.label}</span>
                ))}
              </div>
            )}
          </div>
          {mobileOpen && (
            <button className="sidebar-close" onClick={() => setMobileOpen(false)}>✕</button>
          )}
        </div>

        {/* Global search results */}
        {globalResults.length > 0 && (
          <div className="global-search-results">
            {globalResults.map((result, i) => (
              <div key={i} className="search-result-item" onClick={() => { onGlobalAdd(result); setGlobalResults([]); setGlobalQuery(''); }}>
                {result.avatar && typeof result.avatar === 'string' && result.avatar.length > 0 && (
                  <img className="search-result-avatar" src={result.avatar} alt="" onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                )}
                <div className="search-result-main">
                  <span className="search-result-label">{result.label || result.handle || result.name || result.tag}</span>
                  {result.description && <span className="search-result-desc">{result.description.slice(0, 100)}</span>}
                </div>
                <span className="search-result-add" title="Add to your feed">+</span>
              </div>
            ))}
          </div>
        )}

        <div className="sidebar-categories">
          {categories.map(cat => (
            <div key={cat.id} className="category-group">
              <div className="category-header" onClick={() => onToggleExpand(cat.id)}>
                <input
                  type="checkbox"
                  className="category-checkbox"
                  checked={selectedSources.has(cat.id)}
                  onChange={(e) => {
                    e.stopPropagation();
                    onToggleSource(cat.id);
                  }}
                  onClick={(e) => e.stopPropagation()}
                />
                <span className="category-icon" style={!selectedSources.has(cat.id) ? { opacity: 0.4 } : undefined}>{cat.icon}</span>
                <span className="category-label" style={!selectedSources.has(cat.id) ? { opacity: 0.4 } : undefined}>{cat.label}</span>
                <span className="category-count">{cat.items.length}</span>
                <span className={`category-arrow ${cat.expanded ? 'expanded' : ''}`}>▶</span>
              </div>
              {cat.expanded && (
                <div className="category-items">
                  {/* Per-category filter bar */}
                  <div className="category-search">
                    <input
                      className="input-field category-search-input"
                      type="text"
                      placeholder={cat.id === 'rss' ? `> ${cat.searchPlaceholder || 'Enter URL'}...` : `> Filter ${cat.searchPlaceholder || cat.label.toLowerCase()}...`}
                      value={filterTexts[cat.id] || ''}
                      onChange={e => handleFilter(cat.id, e.target.value)}
                    />
                  </div>

                  {/* RSS URL paste hint */}
                  {cat.id === 'rss' && (
                    <div className="category-empty">Enter an RSS feed URL above, then click + to subscribe.</div>
                  )}

                  {/* Existing items */}
                  {cat.items.length === 0 ? (
                    <span className="category-empty">Nothing here yet.</span>
                  ) : (
                    <div className="category-chips">
                      {cat.items
                        .filter(item => {
                          const filter = filterTexts[cat.id] || '';
                          if (!filter) return true;
                          return item.label.toLowerCase().includes(filter.toLowerCase());
                        })
                        .map(item => (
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
