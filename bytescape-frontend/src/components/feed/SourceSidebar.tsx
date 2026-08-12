import { useState, useEffect, useRef, useCallback } from "react";
import type { SourceCategoryData, SourceItem, SearchResult, SourceCategory } from "../../lib/types";
import { searchSources, addSource } from "../../lib/feed-api";
import { showToast } from "../shared/Toast";
import { DeleteConfirmationPopup } from "../shared/DeleteConfirmationPopup";

interface Props {
  categories: SourceCategoryData[];
  activeFilters: Set<string>;
  selectedSources: Set<string>;
  onToggleItem: (item: SourceItem, category: SourceCategory) => void;
  onToggleSource: (category: SourceCategory) => void;
  onDelete: (item: SourceItem, category: SourceCategory) => void;
  variant: "panel" | "drawer";
  onClose?: () => void;
}

type SearchMode = "all" | "people" | "hashtags" | "feeds" | "communities";

/**
 * SourceSidebar — the control center (D2).
 * Global search with mode chips, per-category sections with filter + items.
 */
export function SourceSidebar({ categories, activeFilters, selectedSources, onToggleItem, onToggleSource, onDelete, variant, onClose }: Props) {
  const [filterTexts, setFilterTexts] = useState<Record<string, string>>({});
  const [deleteTarget, setDeleteTarget] = useState<{ item: SourceItem; category: SourceCategory } | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [_searchMode, setSearchMode] = useState<SearchMode>("all");
  const [showResults, setShowResults] = useState(false);
  const searchRef = useRef<HTMLDivElement>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  // Initialize expanded state: all expanded on desktop, accordion on drawer
  useEffect(() => {
    const init: Record<string, boolean> = {};
    categories.forEach((c) => { init[c.key] = variant === "panel" ? true : false; });
    setExpanded(init);
  }, [categories, variant]);

  // Close search results on click outside
  useEffect(() => {
    const handler = (e: MouseEvent) => {
      if (searchRef.current && !searchRef.current.contains(e.target as Node)) setShowResults(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, []);

  // Global search
  const handleSearch = useCallback((q: string) => {
    setSearchQuery(q);
    // Smart # detection → hashtag mode
    if (q.startsWith("#")) setSearchMode("hashtags");
    if (debounceRef.current) clearTimeout(debounceRef.current);
    if (!q.trim()) { setSearchResults([]); setShowResults(false); return; }
    debounceRef.current = setTimeout(async () => {
      setSearching(true);
      try {
        const results = await searchSources(q);
        setSearchResults(results);
        setShowResults(true);
      } catch { /* silent */ }
      setSearching(false);
    }, 300);
  }, []);

  const handleAddResult = async (r: SearchResult) => {
    try {
      await addSource({ type: "follow", target: r.did });
      showToast(`Added @${r.handle} to your feed!`);
    } catch { showToast("Failed to add source", "error"); }
  };

  const toggleExpand = (key: string) => {
    if (variant === "drawer") {
      // Accordion: close all others
      setExpanded((prev) => {
        const next: Record<string, boolean> = {};
        Object.keys(prev).forEach((k) => { next[k] = k === key ? !prev[k] : false; });
        return next;
      });
    } else {
      setExpanded((prev) => ({ ...prev, [key]: !prev[key] }));
    }
  };

  const sidebarClass = variant === "panel" ? "source-sidebar" : "source-sidebar";

  return (
    <div className={sidebarClass}>
      {variant === "drawer" && (
        <button className="drawer-close" onClick={onClose} aria-label="Close sidebar">✕</button>
      )}

      <div className="source-sidebar-header">
        <h2>Sources</h2>
        <div className="search-bar" ref={searchRef}>
          <input
            value={searchQuery}
            onChange={(e) => handleSearch(e.target.value)}
            onFocus={() => searchResults.length > 0 && setShowResults(true)}
            onKeyDown={(e) => { if (e.key === "Escape") { setShowResults(false); setSearchQuery(""); } }}
            placeholder="> Search/add..."
            aria-label="Search sources"
          />
          {searching && <div className="search-spinner" style={{ position: "absolute", right: 8, top: "50%", transform: "translateY(-50%)", width: 14, height: 14, border: "2px solid var(--border-dim)", borderTopColor: "var(--accent)", borderRadius: "50%", animation: "spin 0.6s linear infinite" }} />}
          {showResults && searchResults.length > 0 && (
            <div className="search-results">
              {searchResults.map((r) => (
                <div key={r.did} className="search-result-item" onClick={() => { handleAddResult(r); setShowResults(false); setSearchQuery(""); }}>
                  <div className="sr-avatar" />
                  <div className="sr-info">
                    <div className="sr-label">{r.display_name ?? r.handle}</div>
                  </div>
                  <div className="sr-add">+</div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {categories.map((cat) => {
        const isOpen = expanded[cat.key] ?? (variant === "panel");
        const filterText = filterTexts[cat.key] ?? "";
        const filtered = filterText
          ? cat.items.filter((i) => i.label.toLowerCase().includes(filterText.toLowerCase()))
          : cat.items;

        return (
          <div className="category-section" key={cat.key}>
            <div className="category-header" onClick={() => toggleExpand(cat.key)}>
              <input
                type="checkbox"
                className="cat-checkbox"
                checked={cat.enabled}
                onChange={(e) => { e.stopPropagation(); onToggleSource(cat.key); }}
                aria-label={`Toggle ${cat.label}`}
              />
              <span className="cat-icon">{cat.icon}</span>
              <span className="cat-label">{cat.label}</span>
              <span className="cat-count">{cat.items.length}</span>
              <span className={`cat-chevron${isOpen ? " open" : ""}`}>▼</span>
            </div>
            <div className={`category-body${isOpen ? "" : " collapsed"}`} style={{ maxHeight: isOpen ? 600 : 0 }}>
              {cat.key !== "following" && (
                <div className="category-filter">
                  <input
                    value={filterText}
                    onChange={(e) => setFilterTexts((prev) => ({ ...prev, [cat.key]: e.target.value }))}
                    placeholder="> filter..."
                    aria-label={`Filter ${cat.label}`}
                  />
                </div>
              )}
              <div className={`category-items${cat.key === "following" ? " rows" : ""}`}>
                {cat.key === "following"
                  ? filtered.map((item) => (
                      <div
                        key={item.id}
                        className={`source-row${selectedSources.has(item.id) ? " selected" : ""}`}
                        onClick={() => onToggleItem(item, cat.key)}
                      >
                        <div className="sr-avatar" />
                        <span className="sr-handle">{item.label}</span>
                        {item.mutual && <span className="sr-mutual">⇄</span>}
                        <button className="sr-delete" onClick={(e) => { e.stopPropagation(); setDeleteTarget({ item, category: cat.key }); }} aria-label={`Remove ${item.label}`}>✕</button>
                      </div>
                    ))
                  : filtered.map((item) => (
                      <button
                        key={item.id}
                        className={`source-chip${activeFilters.has(item.id) ? " selected" : ""}`}
                        onClick={() => onToggleItem(item, cat.key)}
                      >
                        <span className="chip-label">{item.label}</span>
                        <span className="chip-delete" onClick={(e) => { e.stopPropagation(); setDeleteTarget({ item, category: cat.key }); }}>✕</span>
                      </button>
                    ))}
              </div>
            </div>
          </div>
        );
      })}

      {/* RSS Phase 2 placeholder */}
      <div className="source-disabled">📰 RSS — Phase 2</div>

      <DeleteConfirmationPopup
        open={!!deleteTarget}
        title="Delete this source?"
        itemName={deleteTarget?.item.label ?? ""}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) {
            onDelete(deleteTarget.item, deleteTarget.category);
            showToast(`Removed ${deleteTarget.item.label}`);
          }
          setDeleteTarget(null);
        }}
      />
    </div>
  );
}
