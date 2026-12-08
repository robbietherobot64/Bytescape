/** Shared source-panel types. These mirror the main feed's Category/CategoryItem
 * shape so the same panel renders in both surfaces without an app coupling. */

export interface SourceCategoryItem {
  id: string;
  label: string;
  avatar?: string | null;
  source_id: string;
  source_type?: string;
  icon?: string;
}

export interface SourceCategory {
  id: string;
  label: string;
  icon: string;
  items: SourceCategoryItem[];
}

/** One interest-driven community suggestion, already ranked by the backend.
 *  Rendered in the panel's Groups section with a one-click follow. */
export interface SuggestedCommunityItem {
  /** Community actor id — the follow key. */
  id: string;
  /** Community name (row label). */
  label: string;
  /** Compact identity hint, e.g. `@sh.itjust.works · 7.3k`. */
  sublabel?: string;
  /** Full-detail tooltip, e.g. `Cats — c/cats@sh.itjust.works · 7.3k subscribers`. */
  tooltip?: string;
}

/** A generated topic feed from /api/feedgen/topics. */
export interface FeedgenTopic {
  rkey: string;
  name: string;
  description: string;
  tags: string[];
}

/** One search/add result from the host's global source search. */
export interface SourceSearchResult {
  label: string;
  source_id?: string;
  id?: string;
  description?: string;
  avatar?: string;
  source_type?: string;
  uri?: string;
  tag?: string;
  did?: string;
  platform?: string;
}
