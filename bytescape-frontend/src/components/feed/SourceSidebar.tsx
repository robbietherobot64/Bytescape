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

const SEARCH_MODES: { key: SearchMode; label: string }[] = [
  { key: "all", label: "All" },
  { key: "people", label: "People" },
  { key: "hashtags", label: "Hashtags" },
  { key: "feeds", label: "Feeds" },
  { key: "communities", label: "Communities" },
];

/** Map a search result to the source type the `+` button should add. */
function sourceTypeFor(result: SearchResult, mode: SearchMode): "follow" | "feed" | "hashtag" | "subscription" {
  if (result.kind === "hashtag" || mode === "hashtags") return "hashtag";
  if (result.kind === "feed" || mode === "feeds") return "feed";
  if (mode === "communities") return "subscription";
  return "follow";
}

/**
 * SourceSidebar — the control center (D2 / FR-10).
 * Global search with mode chips (incl. smart `#` detection), per-category
 * local filter inputs, category include checkboxes, chip/row items with
 * selection, and delete-with-confirmation (D4).
 */
export function SourceSidebar({ categories, activeFilters, selectedSources, onToggleItem, onToggleSource, onDelete, variant, onClose }: Props) {
  const [filterTexts, setFilterTexts] = useState<Record<string, string>>({});
  const [deleteTarget, setDeleteTarget] = useState<{ item: SourceItem; category: SourceCategory } | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [searchQuery, setSearchQuery] = useState("");
  const [searchMode, setSearchMode] = useState<SearchMode>("all");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [searching, setSearching] = useState(false);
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

  // Global search (300ms debounce, mode-aware, smart # detection)
  const runSearch = useCallback(async (q: string, mode: SearchMode) => {
    setSearching(true);
    try {
      const results = await searchSources(q, mode);
      setSearchResults(results);
      setShowResults(true);
    } catch {
      setSearchResults([]);
    }
    setSearching(false);
  }, []);

  const handleSearch = useCallback((q: string) => {
    setSearchQuery(q);
    if (debounceRef.current) clearTimeout(debounceRef.current);
    if (!q.trim()) { setSearchResults([]); setShowResults(false); return; }
    // Smart # detection → hashtag mode (v1 kept)
    const mode = q.startsWith("#") ? "hashtags" : searchMode;
    if (q.startsWith("#")) setSearchMode("hashtags");
    debounceRef.current = setTimeout(() => runSearch(q, mode), 300);
  }, [searchMode, runSearch]);

  const changeMode = useCallback((mode: SearchMode) => {
    setSearchMode(mode);
    if (searchQuery.trim()) {
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => runSearch(searchQuery, mode), 300);
    }
  }, [searchQuery, runSearch]);

  const handleAddResult = async (r: SearchResult) => {
    const type = sourceTypeFor(r, searchMode);
    const target = r.kind === "hashtag" ? r.handle.replace(/^#/, "") : r.did;
    try {
      await addSource({ type, target, label: r.display_name ?? r.handle });
      showToast(`Added ${r.handle} to your feed!`);
      // Membership changed server-side → full refresh (event-bus contract 6.8)
      document.dispatchEvent(new CustomEvent("bytescape:refreshFeed"));
    } catch {
      showToast("Failed to add source", "error");
    }
  };

  const toggleExpand = (key: string) => {
    if (variant === "drawer") {
      // Accordion: close all others (DESIGN.md)
      setExpanded((prev) => {
        const next: Record<string, boolean> = {};
        Object.keys(prev).forEach((k) => { next[k] = k === key ? !prev[k] : false; });
        return next;
      });
    } else {
      setExpanded((prev) => ({ ...prev, [key]: !prev[key] }));
    }
  };

  return (
    <div className="source-sidebar">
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
          {searching && (
            <div className="search-spinner" aria-hidden="true" />
          )}
          {showResults && (
            <div className="search-results">
              {searchResults.length === 0 && searchQuery.trim() && !searching ? (
                <div className="search-empty">No results found for '{searchQuery}'</div>
              ) : (
                searchResults.map((r) => (
                  <div key={r.did} className="search-result-item" onClick={() => { handleAddResult(r); setShowResults(false); setSearchQuery(""); }}>
                    <div className="sr-avatar">
                      {r.avatar_url ? <img src={r.avatar_url} alt="" /> : <span className="avatar-fallback">{r.handle.replace(/^@/, "").charAt(0).toUpperCase()}</span>}
                    </div>
                    <div className="sr-info">
                      <div className="sr-label">{r.display_name ?? r.handle}</div>
                      <div className="sr-handle-line">{r.handle}</div>
                    </div>
                    <div className="sr-add">+</div>
                  </div>
                ))
              )}
            </div>
          )}
        </div>
        <div className="search-mode-chips" role="group" aria-label="Search mode">
          {SEARCH_MODES.map((m) => (
            <button
              key={m.key}
              className={`search-mode-chip${searchMode === m.key ? " active" : ""}`}
              onClick={() => changeMode(m.key)}
            >
              {m.label}
            </button>
          ))}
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
              <div className="category-filter">
                <input
                  value={filterText}
                  onChange={(e) => setFilterTexts((prev) => ({ ...prev, [cat.key]: e.target.value }))}
                  placeholder="> filter..."
                  aria-label={`Filter ${cat.label}`}
                />
              </div>
              <div className={`category-items${cat.key === "following" ? " rows" : ""}`}>
                {filtered.length === 0 ? (
                  <div className="category-empty">Nothing here yet.</div>
                ) : cat.key === "following" ? (
                  filtered.map((item) => (
                    <div
                      key={item.id}
                      className={`source-row${selectedSources.has(item.id) ? " selected" : ""}`}
                      onClick={() => onToggleItem(item, cat.key)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onToggleItem(item, cat.key); } }}
                    >
                      <div className="sr-avatar">
                        {item.avatar_url ? <img src={item.avatar_url} alt="" /> : <span className="avatar-fallback">{item.label.replace(/^@/, "").charAt(0).toUpperCase()}</span>}
                      </div>
                      <span className="sr-handle">{item.label}</span>
                      {item.mutual && <span className="sr-mutual" title="Mutual">⇄</span>}
                      <button
                        className="sr-delete"
                        onClick={(e) => { e.stopPropagation(); setDeleteTarget({ item, category: cat.key }); }}
                        aria-label={`Remove ${item.label}`}
                      >✕</button>
                    </div>
                  ))
                ) : (
                  filtered.map((item) => (
                    <button
                      key={item.id}
                      className={`source-chip${activeFilters.has(item.id) ? " selected" : ""}`}
                      onClick={() => onToggleItem(item, cat.key)}
                    >
                      {item.icon && <span className="chip-icon">{item.icon}</span>}
                      <span className="chip-label">{item.label}</span>
                      <span
                        className="chip-delete"
                        role="button"
                        tabIndex={0}
                        onClick={(e) => { e.stopPropagation(); setDeleteTarget({ item, category: cat.key }); }}
                        onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); setDeleteTarget({ item, category: cat.key }); } }}
                        aria-label={`Remove ${item.label}`}
                      >✕</span>
                    </button>
                  ))
                )}
              </div>
            </div>
          </div>
        );
      })}

      {/* RSS Phase 2 placeholder (FR-8) */}
      <div className="source-disabled">📰 RSS — Phase 2</div>

      <DeleteConfirmationPopup
        open={!!deleteTarget}
        title="Delete this source?"
        itemName={deleteTarget?.item.label ?? ""}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) onDelete(deleteTarget.item, deleteTarget.category);
          setDeleteTarget(null);
        }}
      />
    </div>
  );
}
