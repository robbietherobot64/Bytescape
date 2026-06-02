import { useState } from 'react';

export interface CategoryItem {
  id: string;
  label: string;
  enabled: boolean;
}

export interface Category {
  id: string;
  label: string;
  icon: string;
  expanded: boolean;
  enabled: boolean;
  items: CategoryItem[];
}

interface Props {
  categories: Category[];
  onToggleCategory: (id: string) => void;
  onToggleItem: (categoryId: string, itemId: string) => void;
  onToggleExpand: (id: string) => void;
  onDelete?: (categoryId: string, itemId: string) => void;
}

export default function CategorySidebar({ categories, onToggleCategory, onToggleItem, onToggleExpand, onDelete }: Props) {
  const [searchText, setSearchText] = useState('');

  return (
    <div className="sidebar-column">
      <div className="sidebar-header">
        <span className="sidebar-title">BYTESCAPE</span>
      </div>

      <div className="sidebar-search">
        <input
          className="input-field sidebar-search-input"
          type="text"
          placeholder="> SEARCH PEOPLE, FEEDS, HASHTAGS..."
          value={searchText}
          onChange={e => setSearchText(e.target.value)}
        />
        {searchText && (
          <div className="sidebar-search-mock">
            <span className="sidebar-search-hint">— search coming soon —</span>
          </div>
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
                {cat.items.length === 0 ? (
                  <span className="category-empty">Nothing here yet</span>
                ) : (
                  <div className="category-chips">
                    {cat.items.map(item => (
                      <span
                        key={item.id}
                        className={`chip ${item.enabled ? 'selected' : ''}`}
                        onClick={() => onToggleItem(cat.id, item.id)}
                      >
                        {item.label}
                        <span className="chip-x" onClick={e => { e.stopPropagation(); onDelete?.(cat.id, item.id); }}>×</span>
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
  );
}
