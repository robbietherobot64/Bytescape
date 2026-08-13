/**
 * ExchangeScreen — the marketplace (FR-21, BYTES-64).
 *
 * Peer-to-peer listing board for `com.bytescape.exchange.listing` records:
 * browse active listings with search/category/sort filters, view counts,
 * create listings, and manage your own (edit, mark sold, delete). Sold and
 * expired listings are hidden from browse and visible in "My Listings".
 *
 * Screen spec: wiki/design/screens/exchange.md. Stack: React 19 + Vite + TS,
 * localStorage prefs (`bytescape_exchange_view`, `bytescape_exchange_sort`,
 * `bytescape_exchange_filters`), and the custom DOM event bus
 * (`bytescape:toast`, `bytescape:viewProfile`).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { displayHandle, formatTime } from "../lib/format";
import {
  listListings,
  createListing,
  updateListing,
  setListingStatus,
  deleteListing,
  fetchCategories,
  uploadListingImage,
  getExchangeView,
  setExchangeView,
  getExchangeSort,
  setExchangeSort,
  getExchangeFilters,
  setExchangeFilters,
  type ListingEntry,
  type ListingSortMode,
  type ListingStatus,
  type CreateListingInput,
} from "../lib/exchange-api";

function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}

/** Deterministic seeded hue from a string (spec §5.4 gradient placeholder). */
function hueFromTitle(title: string): number {
  let h = 0;
  for (let i = 0; i < title.length; i++) h = (h * 31 + title.charCodeAt(i)) % 360;
  return h;
}

const STATUS_LABEL: Record<ListingStatus, string> = {
  active: "ACTIVE",
  sold: "SOLD",
  expired: "EXPIRED",
};

function statusClass(status: ListingStatus): string {
  return `listing-status listing-status-${status}`;
}

/** Shared image-or-placeholder renderer for cards and the detail modal. */
function ListingVisual({ listing, className }: { listing: ListingEntry; className: string }) {
  if (listing.image_urls.length > 0) {
    return <img className={className} src={listing.image_urls[0]} alt="" loading="lazy" />;
  }
  const hue = hueFromTitle(listing.title);
  return (
    <div
      className={`${className} listing-visual-fallback`}
      style={{ background: `linear-gradient(135deg, hsl(${hue} 55% 22%), hsl(${(hue + 40) % 360} 55% 12%))` }}
      aria-hidden="true"
    >
      <span>{listing.title.charAt(0).toUpperCase() || "?"}</span>
    </div>
  );
}

// ── Card ────────────────────────────────────────────────────────────

function ListingCard({
  listing,
  onSelect,
}: {
  listing: ListingEntry;
  onSelect: (listing: ListingEntry) => void;
}) {
  return (
    <button className="listing-card" onClick={() => onSelect(listing)}>
      <ListingVisual listing={listing} className="listing-card-image" />
      <div className="listing-card-body">
        <div className="listing-card-top">
          <span className="listing-card-price">{listing.price || "—"}</span>
          <span className={`listing-status ${statusClass(listing.status)}`}>
            {STATUS_LABEL[listing.status]}
          </span>
        </div>
        <h3 className="listing-card-title">{listing.title}</h3>
        {listing.category && <span className="listing-card-cat">{listing.category}</span>}
        <div className="listing-card-meta">
          <span>{displayHandle(listing.author_handle)}</span>
          <span>· {formatTime(listing.created_at)}</span>
          <span className="listing-card-views">👁 {listing.view_count}</span>
        </div>
      </div>
    </button>
  );
}

// ── Detail modal ────────────────────────────────────────────────────

function ListingDetailModal({
  listing,
  onClose,
  onEdit,
  onChanged,
  onDeleted,
}: {
  listing: ListingEntry;
  onClose: () => void;
  onEdit: (listing: ListingEntry) => void;
  onChanged: (updated: ListingEntry) => void;
  onDeleted: (uri: string) => void;
}) {
  const [imageIndex, setImageIndex] = useState(0);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState(false);

  const images = listing.image_urls;

  const setStatus = async (next: ListingStatus) => {
    setBusy(true);
    try {
      const updated = await setListingStatus(listing.uri, next);
      onChanged(updated);
      showToast(next === "sold" ? "Listing marked as sold." : "Listing re-listed.");
    } catch (e) {
      showToast((e as Error).message, "error");
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    try {
      await deleteListing(listing.uri);
      showToast("Listing deleted.");
      onDeleted(listing.uri);
      onClose();
    } catch (e) {
      showToast((e as Error).message, "error");
      setBusy(false);
    }
  };

  return (
    <div className="listing-modal-backdrop" onClick={onClose}>
      <div className="listing-modal" role="dialog" aria-modal="true" aria-label={listing.title} onClick={(e) => e.stopPropagation()}>
        <button className="listing-modal-close" onClick={onClose} aria-label="Close">✕</button>

        {images.length > 0 ? (
          <div className="listing-modal-gallery">
            <img className="listing-modal-image" src={images[imageIndex]} alt="" />
            {images.length > 1 && (
              <div className="listing-modal-gallery-nav">
                <button
                  onClick={() => setImageIndex((i) => (i - 1 + images.length) % images.length)}
                  aria-label="Previous image"
                >
                  ‹
                </button>
                <span>{imageIndex + 1} / {images.length}</span>
                <button
                  onClick={() => setImageIndex((i) => (i + 1) % images.length)}
                  aria-label="Next image"
                >
                  ›
                </button>
              </div>
            )}
          </div>
        ) : (
          <ListingVisual listing={listing} className="listing-modal-image" />
        )}

        <div className="listing-modal-body">
          <div className="listing-modal-top">
            <h2 className="listing-modal-title">{listing.title}</h2>
            <span className={`listing-status ${statusClass(listing.status)}`}>
              {STATUS_LABEL[listing.status]}
            </span>
          </div>
          <div className="listing-modal-price">{listing.price || "Free / Trade"}</div>
          {listing.category && <span className="listing-card-cat">{listing.category}</span>}
          {listing.description && <p className="listing-modal-desc">{listing.description}</p>}
          <p className="listing-modal-meta">
            Posted {formatTime(listing.created_at)} ago by{" "}
            <button
              className="listing-modal-author"
              onClick={() =>
                document.dispatchEvent(
                  new CustomEvent("bytescape:viewProfile", { detail: { handle: listing.author_handle } }),
                )
              }
            >
              {displayHandle(listing.author_handle)}
            </button>
            {" "}· 👁 {listing.view_count} views
          </p>

          {listing.is_owner ? (
            <div className="listing-owner-actions">
              <button className="import-cta" disabled={busy} onClick={() => onEdit(listing)}>
                ✏️ Edit
              </button>
              {listing.status !== "sold" ? (
                <button className="import-cta" disabled={busy} onClick={() => void setStatus("sold")}>
                  ✓ Mark Sold
                </button>
              ) : (
                <button className="import-cta" disabled={busy} onClick={() => void setStatus("active")}>
                  ↺ Re-list
                </button>
              )}
              {confirmDelete ? (
                <span className="listing-confirm-delete">
                  Sure?
                  <button className="import-cta danger" disabled={busy} onClick={() => void remove()}>
                    Yes, delete
                  </button>
                  <button className="import-cta" disabled={busy} onClick={() => setConfirmDelete(false)}>
                    Cancel
                  </button>
                </span>
              ) : (
                <button className="import-cta danger" disabled={busy} onClick={() => setConfirmDelete(true)}>
                  🗑 Delete
                </button>
              )}
            </div>
          ) : (
            <button
              className="import-cta primary"
              onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openComposer"))}
            >
              💬 Message Seller
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

// ── Create / edit form ──────────────────────────────────────────────

function ListingFormModal({
  onClose,
  onSaved,
  existing,
}: {
  onClose: () => void;
  onSaved: (listing: ListingEntry) => void;
  existing?: ListingEntry | null;
}) {
  const [title, setTitle] = useState(existing?.title ?? "");
  const [description, setDescription] = useState(existing?.description ?? "");
  const [price, setPrice] = useState(existing?.price ?? "");
  const [category, setCategory] = useState(existing?.category ?? "");
  const [categories, setCategories] = useState<string[]>([]);
  const [images, setImages] = useState<string[]>(existing?.image_urls ?? []);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    fetchCategories()
      .then(setCategories)
      .catch(() => {});
  }, []);

  const addImage = async (file: File) => {
    setBusy(true);
    setError(null);
    try {
      const { url } = await uploadListingImage(file);
      setImages((prev) => (prev.length >= 4 ? prev : [...prev, url]));
    } catch (e) {
      setError((e as Error).message || "Image upload failed.");
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    setBusy(true);
    setError(null);
    const input: CreateListingInput = {
      title: title.trim(),
      description: description.trim() || undefined,
      price: price.trim() || undefined,
      category: category.trim() || undefined,
      image_urls: images.length > 0 ? images : undefined,
    };
    try {
      const saved = existing
        ? await updateListing(existing.uri, input)
        : await createListing(input);
      showToast(existing ? "Listing updated." : "Listing posted.");
      onSaved(saved);
      onClose();
    } catch (e) {
      setError((e as Error).message || "Could not save the listing.");
      setBusy(false);
    }
  };

  return (
    <div className="listing-modal-backdrop" onClick={onClose}>
      <div className="listing-modal listing-form-modal" role="dialog" aria-modal="true" aria-label={existing ? "Edit listing" : "Post a listing"} onClick={(e) => e.stopPropagation()}>
        <button className="listing-modal-close" onClick={onClose} aria-label="Close">✕</button>
        <h2 className="listing-form-title">{existing ? "✏️ Edit Listing" : "> POST LISTING"}</h2>

        <label className="listing-form-field">
          <span>Title *</span>
          <input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="What are you listing?"
            maxLength={200}
            aria-label="Listing title"
          />
        </label>

        <label className="listing-form-field">
          <span>Price</span>
          <input
            value={price}
            onChange={(e) => setPrice(e.target.value)}
            placeholder='Free-form — "Free", "$50", "Trade", "OBO"…'
            maxLength={100}
            aria-label="Price"
          />
        </label>

        <label className="listing-form-field">
          <span>Category</span>
          <select value={category} onChange={(e) => setCategory(e.target.value)} aria-label="Category">
            <option value="">All Categories</option>
            {categories.map((c) => (
              <option key={c} value={c}>{c}</option>
            ))}
          </select>
        </label>

        <label className="listing-form-field">
          <span>Description</span>
          <textarea
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="Condition, pickup details, specs…"
            rows={4}
            maxLength={3000}
            aria-label="Description"
          />
        </label>

        <div className="listing-form-field">
          <span>Images (max 4)</span>
          <div className="listing-form-images">
            {images.map((url, i) => (
              <div key={url} className="listing-form-image">
                <img src={url} alt="" />
                <button
                  className="listing-form-image-remove"
                  onClick={() => setImages((prev) => prev.filter((_, idx) => idx !== i))}
                  aria-label="Remove image"
                >
                  ✕
                </button>
              </div>
            ))}
            {images.length < 4 && (
              <label className="listing-form-image-add">
                ＋ Add
                <input
                  type="file"
                  accept="image/*"
                  disabled={busy}
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    if (f) void addImage(f);
                    e.target.value = "";
                  }}
                />
              </label>
            )}
          </div>
        </div>

        {error && <p className="listing-form-error">{error}</p>}

        <div className="listing-form-actions">
          <button className="import-cta" onClick={onClose} disabled={busy}>Cancel</button>
          <button className="import-cta primary" onClick={() => void save()} disabled={busy || !title.trim()}>
            {busy ? "Saving…" : existing ? "> SAVE CHANGES" : "> POST LISTING"}
          </button>
        </div>
      </div>
    </div>
  );
}

// ── Screen ──────────────────────────────────────────────────────────

export function ExchangeScreen({ userHandle, viewerDid }: { userHandle?: string; viewerDid?: string | null }) {
  const navigate = useNavigate();
  const initialFilters = getExchangeFilters();
  const [listings, setListings] = useState<ListingEntry[]>([]);
  const [status, setStatus] = useState<"loading" | "error" | "ready">("loading");
  const [cursor, setCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [searchQuery, setSearchQuery] = useState(initialFilters.search);
  const [categoryFilter, setCategoryFilter] = useState<string | null>(initialFilters.category);
  const [categories, setCategories] = useState<string[]>([]);
  const [sortMode, setSortMode] = useState<ListingSortMode>(getExchangeSort);
  const [viewMode, setViewMode] = useState<"grid" | "list">(getExchangeView);
  const [ownOnly, setOwnOnly] = useState(false);
  const [selectedListing, setSelectedListing] = useState<ListingEntry | null>(null);
  const [showForm, setShowForm] = useState(false);
  const [editingListing, setEditingListing] = useState<ListingEntry | null>(null);
  const [error, setError] = useState<string | null>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  useEffect(() => {
    fetchCategories().then(setCategories).catch(() => {});
  }, []);

  const load = useCallback(
    async (c?: string | null) => {
      if (c) {
        setLoadingMore(true);
      } else {
        setStatus("loading");
        setError(null);
      }
      try {
        const res = await listListings({
          search: searchQuery || undefined,
          category: categoryFilter ?? undefined,
          sort: sortMode,
          cursor: c ?? undefined,
          limit: 30,
          status: ownOnly ? "all" : undefined,
          author: ownOnly && viewerDid ? viewerDid : undefined,
        });
        setListings((prev) => (c ? [...prev, ...res.listings] : res.listings));
        setCursor(res.cursor ?? null);
        setStatus("ready");
      } catch (e) {
        if (!c) {
          setStatus("error");
          setError((e as Error).message || "Could not load listings.");
        }
      } finally {
        setLoadingMore(false);
      }
    },
    [searchQuery, categoryFilter, sortMode, ownOnly, viewerDid],
  );

  // Reload on filter/sort/tab change (debounced search).
  useEffect(() => {
    if (debounceRef.current) clearTimeout(debounceRef.current);
    debounceRef.current = setTimeout(() => void load(), searchQuery ? 300 : 0);
    return () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
    };
  }, [load]);

  const changeSort = (s: ListingSortMode) => {
    setSortMode(s);
    setExchangeSort(s);
  };

  const changeCategory = (c: string | null) => {
    setCategoryFilter(c);
    setExchangeFilters({ search: searchQuery, category: c });
  };

  const updateListingInState = (updated: ListingEntry) => {
    setListings((prev) => prev.map((l) => (l.uri === updated.uri ? updated : l)));
    setSelectedListing((prev) => (prev?.uri === updated.uri ? updated : prev));
    void load();
  };

  const removeListingFromState = (uri: string) => {
    setListings((prev) => prev.filter((l) => l.uri !== uri));
    setSelectedListing(null);
    void load();
  };

  const hasFilters =
    searchQuery.trim() !== "" || categoryFilter !== null || sortMode !== "newest" || ownOnly;

  const clearFilters = () => {
    setSearchQuery("");
    setCategoryFilter(null);
    setSortMode("newest");
    setExchangeSort("newest");
    setExchangeFilters({ search: "", category: null });
  };

  return (
    <div className="exchange-screen">
      <TabBar activeTab="exchange" onTabChange={() => {}} userHandle={userHandle} />

      <div className="exchange-shell">
        <header className="exchange-header">
          <div>
            <h1>🏪 Exchange</h1>
            <p className="exchange-sub">
              The Bytescape marketplace — a peer-to-peer listing board for
              buying, selling, and trading. No checkout, no escrow: listings
              live on your PDS, contact happens through DMs.
            </p>
          </div>
          <div className="exchange-header-actions">
            {viewerDid && (
              <div className="exchange-own-toggle" role="group" aria-label="Listing scope">
                <button
                  className={`exchange-own-btn${!ownOnly ? " active" : ""}`}
                  aria-pressed={!ownOnly}
                  onClick={() => setOwnOnly(false)}
                >
                  All Listings
                </button>
                <button
                  className={`exchange-own-btn${ownOnly ? " active" : ""}`}
                  aria-pressed={ownOnly}
                  onClick={() => setOwnOnly(true)}
                >
                  My Listings
                </button>
              </div>
            )}
            <div className="exchange-view-toggle" role="group" aria-label="View mode">
              <button
                className={`exchange-view-btn${viewMode === "grid" ? " active" : ""}`}
                aria-pressed={viewMode === "grid"}
                onClick={() => {
                  setViewMode("grid");
                  setExchangeView("grid");
                }}
              >
                ▦ Grid
              </button>
              <button
                className={`exchange-view-btn${viewMode === "list" ? " active" : ""}`}
                aria-pressed={viewMode === "list"}
                onClick={() => {
                  setViewMode("list");
                  setExchangeView("list");
                }}
              >
                ☰ List
              </button>
            </div>
            {viewerDid ? (
              <button className="import-cta primary" onClick={() => setShowForm(true)}>
                {"> POST LISTING"}
              </button>
            ) : (
              <button className="import-cta" onClick={() => navigate("/login")}>
                Log in to post a listing
              </button>
            )}
          </div>
        </header>

        {/* Search / filter bar (spec §3.1) */}
        <div className="exchange-filter-bar">
          <input
            className="exchange-search"
            type="search"
            value={searchQuery}
            onChange={(e) => {
              setSearchQuery(e.target.value);
              setExchangeFilters({ search: e.target.value, category: categoryFilter });
            }}
            placeholder="> Search listings…"
            aria-label="Search listings"
          />
          <select
            className="exchange-sort"
            value={sortMode}
            onChange={(e) => changeSort(e.target.value as ListingSortMode)}
            aria-label="Sort listings"
          >
            <option value="newest">Sort: Newest</option>
            <option value="price-asc">Sort: Price ↑</option>
            <option value="price-desc">Sort: Price ↓</option>
            <option value="most-viewed">Sort: Most viewed</option>
          </select>
          <div className="exchange-category-chips" role="group" aria-label="Filter by category">
            <button
              className={`exchange-cat-chip${categoryFilter === null ? " active" : ""}`}
              aria-pressed={categoryFilter === null}
              onClick={() => changeCategory(null)}
            >
              All
            </button>
            {categories.map((c) => (
              <button
                key={c}
                className={`exchange-cat-chip${categoryFilter === c ? " active" : ""}`}
                aria-pressed={categoryFilter === c}
                onClick={() => changeCategory(categoryFilter === c ? null : c)}
              >
                {c}
              </button>
            ))}
          </div>
          {hasFilters && (
            <button className="exchange-clear-filters" onClick={clearFilters}>
              ✕ Clear filters
            </button>
          )}
        </div>

        {ownOnly && viewerDid && (
          <p className="exchange-own-note">
            Showing all of your listings — active, sold, and expired.
          </p>
        )}

        {error && status === "error" && (
          <div className="exchange-empty">
            <p>⚠ Something went wrong</p>
            <p className="exchange-empty-sub">{error}</p>
            <button className="import-cta primary" onClick={() => void load()}>
              {"> RETRY"}
            </button>
          </div>
        )}

        {status === "ready" && listings.length === 0 && (
          <div className="exchange-empty">
            <p>🏪 {hasFilters ? "No listings found" : "No listings yet"}</p>
            <p className="exchange-empty-sub">
              {hasFilters
                ? "Try a different search or filter."
                : "Be the first to post one!"}
            </p>
            {hasFilters ? (
              <button className="import-cta" onClick={clearFilters}>
                {"> CLEAR FILTERS"}
              </button>
            ) : viewerDid ? (
              <button className="import-cta primary" onClick={() => setShowForm(true)}>
                {"> POST LISTING"}
              </button>
            ) : (
              <button className="import-cta" onClick={() => navigate("/login")}>
                Log in to post a listing
              </button>
            )}
          </div>
        )}

        {status === "ready" && listings.length > 0 && (
          <div className={`exchange-grid exchange-grid-${viewMode}`}>
            {listings.map((l) => (
              <ListingCard key={l.uri} listing={l} onSelect={setSelectedListing} />
            ))}
          </div>
        )}

        {status === "loading" && (
          <div className={`exchange-grid exchange-grid-${viewMode}`}>
            {Array.from({ length: 6 }, (_, i) => (
              <div key={i} className={`skeleton ${viewMode === "grid" ? "listing-skeleton-card" : "listing-skeleton-row"}`} />
            ))}
          </div>
        )}

        {cursor && status === "ready" && (
          <button className="vault-load-more" onClick={() => void load(cursor)} disabled={loadingMore}>
            {loadingMore ? "⟳ Loading..." : "> LOAD MORE LISTINGS"}
          </button>
        )}
      </div>

      <MobileNav />

      {selectedListing && (
        <ListingDetailModal
          listing={selectedListing}
          onClose={() => setSelectedListing(null)}
          onEdit={(l) => {
            setSelectedListing(null);
            setEditingListing(l);
          }}
          onChanged={updateListingInState}
          onDeleted={removeListingFromState}
        />
      )}
      {showForm && (
        <ListingFormModal
          onClose={() => setShowForm(false)}
          onSaved={(saved) => {
            setListings((prev) => [saved, ...prev]);
            void load();
          }}
        />
      )}
      {editingListing && (
        <ListingFormModal
          existing={editingListing}
          onClose={() => setEditingListing(null)}
          onSaved={(saved) => {
            updateListingInState(saved);
            setEditingListing(null);
          }}
        />
      )}
    </div>
  );
}
