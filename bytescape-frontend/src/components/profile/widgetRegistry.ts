/**
 * Widget registry — the single source of truth for the profile grid (spec 4.6).
 * Drives the palette, the grid render switch, and mobile grouping.
 * 16 shipping types: the PRD's "12+" fully delivered, including the wall.
 */
import type { ProfileWidget, WidgetTheme } from "../../lib/profile-types";

export interface WidgetTypeDef {
  id: string;
  label: string;
  icon: string;
  defaultSize: { w: number; h: number };
  /** Configurable in place (theme editor / sections modal) */
  configurable: boolean;
  /** Content-bearing widgets get an inline confirm before delete */
  confirmDelete: boolean;
  /** Mobile accordion group (MobileProfileRender) */
  mobileGroup: "about" | "posts" | "connections" | "more";
}

export const WIDGET_REGISTRY: WidgetTypeDef[] = [
  { id: "profile_header", label: "Profile Header", icon: "🪪", defaultSize: { w: 10, h: 15 }, configurable: true, confirmDelete: false, mobileGroup: "about" },
  { id: "navigation", label: "Navigation", icon: "🧭", defaultSize: { w: 5, h: 12 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "posts", label: "Posts", icon: "📰", defaultSize: { w: 10, h: 20 }, configurable: false, confirmDelete: false, mobileGroup: "posts" },
  { id: "interests", label: "Interests", icon: "⭐", defaultSize: { w: 5, h: 10 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "friends", label: "Followers", icon: "👥", defaultSize: { w: 5, h: 10 }, configurable: false, confirmDelete: false, mobileGroup: "connections" },
  { id: "following", label: "Following", icon: "👤", defaultSize: { w: 5, h: 10 }, configurable: false, confirmDelete: false, mobileGroup: "connections" },
  { id: "music_player", label: "Music Player", icon: "🎵", defaultSize: { w: 5, h: 8 }, configurable: false, confirmDelete: false, mobileGroup: "more" },
  { id: "photo_gallery", label: "Photo Gallery", icon: "🖼️", defaultSize: { w: 5, h: 10 }, configurable: false, confirmDelete: true, mobileGroup: "posts" },
  { id: "custom_links", label: "Custom Links", icon: "🔗", defaultSize: { w: 5, h: 8 }, configurable: false, confirmDelete: true, mobileGroup: "more" },
  { id: "status", label: "Status", icon: "💬", defaultSize: { w: 5, h: 4 }, configurable: false, confirmDelete: false, mobileGroup: "more" },
  { id: "about", label: "About", icon: "📄", defaultSize: { w: 5, h: 10 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "avatar_name", label: "Avatar + Name", icon: "🪞", defaultSize: { w: 5, h: 6 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "banner", label: "Banner", icon: "🖼️", defaultSize: { w: 10, h: 6 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "stats", label: "Stats", icon: "📊", defaultSize: { w: 5, h: 5 }, configurable: false, confirmDelete: false, mobileGroup: "about" },
  { id: "visitor_counter", label: "Visitor Counter", icon: "👁️", defaultSize: { w: 5, h: 8 }, configurable: false, confirmDelete: false, mobileGroup: "more" },
  { id: "wall", label: "Wall", icon: "📖", defaultSize: { w: 10, h: 12 }, configurable: false, confirmDelete: false, mobileGroup: "posts" },
];

export function widgetDef(type: string): WidgetTypeDef | undefined {
  return WIDGET_REGISTRY.find((w) => w.id === type);
}

/** Default layout when a user has never customized (spec 3.1). */
export function defaultLayout(): ProfileWidget[] {
  return [
    { i: "nav", x: 0, y: 0, w: 5, h: 12, type: "navigation" },
    { i: "header", x: 5, y: 0, w: 10, h: 15, type: "profile_header" },
    { i: "interests", x: 15, y: 0, w: 5, h: 10, type: "interests" },
    { i: "feed", x: 5, y: 15, w: 10, h: 20, type: "posts" },
    { i: "counter", x: 15, y: 10, w: 5, h: 8, type: "visitor_counter" },
    { i: "wall", x: 5, y: 35, w: 10, h: 12, type: "wall" },
  ];
}

/** Default per-widget themes (v1 shape kept). */
export function defaultThemes(): WidgetTheme[] {
  return [
    {
      id: "default",
      name: "Default",
      background: "#0e0e0e",
      border_color: "#1e1e1e",
      border_radius: 8,
      text_color: "#c9d1d9",
      font_family: "System",
      padding: 12,
      shadow: "none",
    },
  ];
}

/** Theme presets (spec 4.5 / R-10): Terminal, GeoCities 1999, Windows XP Aero. */
export interface ThemePreset {
  id: string;
  name: string;
  swatch: string;
  css: Record<string, string>;
}

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: "terminal",
    name: "Terminal",
    swatch: "#00ff41",
    css: {
      "--theme-bg": "#0a0a0a",
      "--theme-surface": "#111111",
      "--theme-accent": "#00ff41",
      "--theme-text": "#00ff41",
      "--theme-muted": "#8b949e",
      "--theme-border": "#00ff41",
    },
  },
  {
    id: "1999",
    name: "GeoCities 1999",
    swatch: "#ff00ff",
    css: {
      "--theme-bg": "#000080",
      "--theme-surface": "#1a1a6e",
      "--theme-accent": "#ffff00",
      "--theme-text": "#ffffff",
      "--theme-muted": "#c0c0ff",
      "--theme-border": "#ffff00",
    },
  },
  {
    id: "xp",
    name: "Windows XP Aero",
    swatch: "#0085ff",
    css: {
      "--theme-bg": "#0a2a4a",
      "--theme-surface": "#123a5e",
      "--theme-accent": "#4fc3ff",
      "--theme-text": "#e8f4ff",
      "--theme-muted": "#9db8cc",
      "--theme-border": "#4fc3ff",
    },
  },
];

export function themePreset(id: string | null | undefined): ThemePreset | undefined {
  if (!id) return undefined;
  return THEME_PRESETS.find((t) => t.id === id);
}

/** Font family options for the per-widget theme editor (v1 kept, Comic Sans stays). */
export const FONT_OPTIONS = [
  "System",
  "Monospace",
  "Retro",
  "Comic Sans",
  "Segoe UI",
] as const;

/** Interest categories for the picker (v1 INTEREST_CATEGORIES structure, spec 4.4). */
export interface InterestCategory {
  id: string;
  label: string;
  icon: string;
  interests: { id: string; label: string }[];
}

export const INTEREST_CATEGORIES: InterestCategory[] = [
  {
    id: "music",
    label: "Music",
    icon: "🎵",
    interests: [
      { id: "rock", label: "Rock" },
      { id: "jazz", label: "Jazz" },
      { id: "techno", label: "Techno" },
      { id: "punk", label: "Punk" },
      { id: "hiphop", label: "Hip-Hop" },
      { id: "classical", label: "Classical" },
    ],
  },
  {
    id: "gaming",
    label: "Gaming",
    icon: "🎮",
    interests: [
      { id: "rpg", label: "RPG" },
      { id: "fps", label: "FPS" },
      { id: "retro", label: "Retro" },
      { id: "strategy", label: "Strategy" },
      { id: "indie", label: "Indie" },
      { id: "mmo", label: "MMO" },
    ],
  },
  {
    id: "books",
    label: "Books",
    icon: "📚",
    interests: [
      { id: "scifi", label: "Sci-fi" },
      { id: "fantasy", label: "Fantasy" },
      { id: "mystery", label: "Mystery" },
      { id: "nonfiction", label: "Non-fiction" },
      { id: "poetry", label: "Poetry" },
    ],
  },
  {
    id: "film",
    label: "Film & TV",
    icon: "🎬",
    interests: [
      { id: "anime", label: "Anime" },
      { id: "horror", label: "Horror" },
      { id: "documentary", label: "Documentary" },
      { id: "sitcom", label: "Sitcom" },
      { id: "scifi_film", label: "Sci-fi" },
    ],
  },
  {
    id: "sports",
    label: "Sports",
    icon: "🏃",
    interests: [
      { id: "cycling", label: "Cycling" },
      { id: "climbing", label: "Climbing" },
      { id: "running", label: "Running" },
      { id: "football", label: "Football" },
      { id: "basketball", label: "Basketball" },
    ],
  },
  {
    id: "food",
    label: "Food",
    icon: "🍜",
    interests: [
      { id: "cooking", label: "Cooking" },
      { id: "coffee", label: "Coffee" },
      { id: "baking", label: "Baking" },
      { id: "vegan", label: "Vegan" },
      { id: "streetfood", label: "Street Food" },
    ],
  },
];

/** Resolve an interest id to a label; unknown ids render as plain text (v1 getLabel). */
export function interestLabel(id: string): string {
  for (const cat of INTEREST_CATEGORIES) {
    const found = cat.interests.find((i) => i.id === id);
    if (found) return found.label;
  }
  return id;
}

/** Interest icon for a preset id (used in the picker's selected list). */
export function interestIcon(id: string): string {
  for (const cat of INTEREST_CATEGORIES) {
    if (cat.interests.some((i) => i.id === id)) return cat.icon;
  }
  return "⭐";
}

export const MAX_INTERESTS = 20;
