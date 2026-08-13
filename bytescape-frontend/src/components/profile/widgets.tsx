/**
 * Small catalog widget bodies (spec 4.6): About, AvatarName, Banner, Stats,
 * Status, CustomLinks, MusicPlayer, PhotoGallery, Friends, Following.
 * Each is a self-contained body rendered inside a grid cell by ProfileGrid.
 */
import { useState } from "react";
import type { Profile, FollowEntry } from "../../lib/profile-types";
import { interestLabel } from "./widgetRegistry";
import { avatarInitial, displayHandle, formatCount } from "../../lib/format";

/* ── About ─────────────────────────────────────────────────────────── */

export function AboutWidget({ profile }: { profile: Profile }) {
  const fields = profile.custom_profile_fields ?? [];
  const visible = fields.filter((f) => f.value && f.value.trim() !== "");
  if (visible.length === 0) {
    return <div className="widget-empty">No details yet.</div>;
  }
  return (
    <div className="about-widget">
      {visible.map((f) => (
        <div className="about-field" key={f.key}>
          <span className="about-label">{f.icon ? `${f.icon} ` : ""}{f.label}</span>
          <span className="about-value">{f.value}</span>
        </div>
      ))}
    </div>
  );
}

/* ── Avatar + Name ─────────────────────────────────────────────────── */

export function AvatarNameWidget({ profile }: { profile: Profile }) {
  return (
    <div className="avatar-name-widget">
      {profile.avatar_url ? (
        <img className="anw-avatar" src={profile.avatar_url} alt={profile.display_name ?? profile.username} />
      ) : (
        <div className="anw-avatar anw-fallback">{avatarInitial(profile.username, profile.display_name ?? undefined)}</div>
      )}
      <div className="anw-name">{profile.display_name || profile.username}</div>
      <div className="anw-handle">{displayHandle(profile.username)}</div>
    </div>
  );
}

/* ── Banner ──────────────────────────────────────────────────────────── */

export function BannerWidget({ profile }: { profile: Profile }) {
  if (!profile.header_url) {
    return <div className="banner-widget banner-empty" />;
  }
  return <img className="banner-widget" src={profile.header_url} alt="Profile banner" />;
}

/* ── Stats ──────────────────────────────────────────────────────────── */

export function StatsWidget({ profile, onNavigate }: { profile: Profile; onNavigate?: (page: string) => void }) {
  const stats = profile.stats;
  return (
    <div className="stats-widget">
      <button className="stat-cell" onClick={() => onNavigate?.("followers")} aria-label={`${stats.followers} followers`}>
        <span className="stat-num">{formatCount(stats.posts)}</span>
        <span className="stat-label">posts</span>
      </button>
      <button className="stat-cell" onClick={() => onNavigate?.("followers")} aria-label={`${stats.followers} followers`}>
        <span className="stat-num">{formatCount(stats.followers)}</span>
        <span className="stat-label">followers</span>
      </button>
      <button className="stat-cell" onClick={() => onNavigate?.("following")} aria-label={`${stats.following} following`}>
        <span className="stat-num">{formatCount(stats.following)}</span>
        <span className="stat-label">following</span>
      </button>
    </div>
  );
}

/* ── Status ─────────────────────────────────────────────────────────── */

export function StatusWidget({ profile }: { profile: Profile }) {
  const status = (profile.custom_profile_fields ?? []).find((f) => f.key === "status");
  if (!status?.value) {
    return <div className="widget-empty">💬 no status set</div>;
  }
  return <div className="status-widget">💬 {status.value}</div>;
}

/* ── Custom Links ────────────────────────────────────────────────────── */

export interface CustomLink {
  id: string;
  label: string;
  url: string;
}

export function CustomLinksWidget({
  links,
  isOwn,
  onChange,
}: {
  links: CustomLink[];
  isOwn: boolean;
  onChange?: (links: CustomLink[]) => void;
}) {
  const [label, setLabel] = useState("");
  const [url, setUrl] = useState("");

  const add = () => {
    if (!label.trim() || !url.trim() || !onChange) return;
    onChange([...links, { id: `link-${Date.now()}`, label: label.trim(), url: url.trim() }]);
    setLabel("");
    setUrl("");
  };

  const remove = (id: string) => {
    if (!onChange) return;
    onChange(links.filter((l) => l.id !== id));
  };

  if (links.length === 0 && !isOwn) {
    return <div className="widget-empty">No links yet.</div>;
  }

  return (
    <div className="custom-links-widget">
      {links.map((l) => (
        <div className="custom-link-row" key={l.id}>
          <a href={l.url} target="_blank" rel="noreferrer" className="custom-link">
            🔗 {l.label}
          </a>
          {isOwn && onChange && (
            <button className="widget-inline-del" onClick={() => remove(l.id)} aria-label={`Remove ${l.label}`}>✕</button>
          )}
        </div>
      ))}
      {isOwn && onChange && (
        <div className="custom-link-form">
          <input value={label} onChange={(e) => setLabel(e.target.value)} placeholder="Label" aria-label="Link label" />
          <input value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://…" aria-label="Link URL" />
          <button className="widget-inline-add" onClick={add} aria-label="Add link">+</button>
        </div>
      )}
    </div>
  );
}

/* ── Music Player ───────────────────────────────────────────────────── */

export interface MusicTrack {
  id: string;
  provider: "spotify" | "bandcamp" | "soundcloud";
  url: string;
  title?: string;
}

/** Build an embed URL for a provider URL (v1 defect #27 fixed: track/album/playlist). */
export function musicEmbedUrl(provider: string, url: string): string {
  try {
    const u = new URL(url);
    if (provider === "spotify") {
      // /track/…, /album/…, /playlist/… all embed the same way
      const path = u.pathname.replace(/^\/+/, "");
      return `https://open.spotify.com/embed/${path}`;
    }
    if (provider === "bandcamp") {
      return `${u.origin}${u.pathname}${u.search}`;
    }
    if (provider === "soundcloud") {
      return `https://w.soundcloud.com/player/?url=${encodeURIComponent(url)}&color=%2300ff41`;
    }
  } catch {
    /* malformed URL — fall through */
  }
  return url;
}

export function MusicPlayerWidget({
  tracks,
  isOwn,
  onChange,
}: {
  tracks: MusicTrack[];
  isOwn: boolean;
  onChange?: (tracks: MusicTrack[]) => void;
}) {
  const [provider, setProvider] = useState<MusicTrack["provider"]>("spotify");
  const [url, setUrl] = useState("");

  const add = () => {
    if (!url.trim() || !onChange) return;
    onChange([...tracks, { id: `music-${Date.now()}`, provider, url: url.trim() }]);
    setUrl("");
  };

  const remove = (id: string) => {
    if (!onChange) return;
    onChange(tracks.filter((t) => t.id !== id));
  };

  if (tracks.length === 0 && !isOwn) {
    return <div className="widget-empty">🎵 no music yet</div>;
  }

  return (
    <div className="music-widget">
      {tracks.map((t) => (
        <div className="music-track" key={t.id}>
          <iframe
            title={t.title ?? "Music embed"}
            src={musicEmbedUrl(t.provider, t.url)}
            width="100%"
            height="80"
            frameBorder="0"
            allow="encrypted-media"
            loading="lazy"
          />
          {isOwn && onChange && (
            <button className="widget-inline-del" onClick={() => remove(t.id)} aria-label="Remove track">✕</button>
          )}
        </div>
      ))}
      {isOwn && onChange && (
        <div className="music-form">
          <select value={provider} onChange={(e) => setProvider(e.target.value as MusicTrack["provider"])} aria-label="Provider">
            <option value="spotify">Spotify</option>
            <option value="bandcamp">Bandcamp</option>
            <option value="soundcloud">SoundCloud</option>
          </select>
          <input value={url} onChange={(e) => setUrl(e.target.value)} placeholder="Track / album / playlist URL" aria-label="Track URL" />
          <button className="widget-inline-add" onClick={add} aria-label="Add track">+</button>
        </div>
      )}
    </div>
  );
}

/* ── Photo Gallery ──────────────────────────────────────────────────── */

export interface GalleryPhoto {
  id: string;
  url: string;
  alt?: string;
}

export function PhotoGalleryWidget({
  photos,
  isOwn,
  onChange,
}: {
  photos: GalleryPhoto[];
  isOwn: boolean;
  onChange?: (photos: GalleryPhoto[]) => void;
}) {
  const [lightbox, setLightbox] = useState<GalleryPhoto | null>(null);

  const addFromUrl = () => {
    const url = window.prompt("Paste an image URL to add to your gallery:");
    if (url && onChange) {
      onChange([...photos, { id: `photo-${Date.now()}`, url }]);
    }
  };

  const remove = (id: string) => {
    if (!onChange) return;
    onChange(photos.filter((p) => p.id !== id));
  };

  if (photos.length === 0 && !isOwn) {
    return <div className="widget-empty">🖼️ no photos yet</div>;
  }

  return (
    <div className="gallery-widget">
      <div className="gallery-grid">
        {photos.map((p) => (
          <div className="gallery-item" key={p.id}>
            <img src={p.url} alt={p.alt ?? "Gallery photo"} onClick={() => setLightbox(p)} />
            {isOwn && onChange && (
              <button className="widget-inline-del" onClick={() => remove(p.id)} aria-label="Remove photo">✕</button>
            )}
          </div>
        ))}
      </div>
      {isOwn && onChange && (
        <button className="gallery-add" onClick={addFromUrl} aria-label="Add photo by URL">+ add photo</button>
      )}
      {lightbox && (
        <div className="gallery-lightbox" onClick={() => setLightbox(null)} role="presentation">
          <img src={lightbox.url} alt={lightbox.alt ?? "Gallery photo"} />
        </div>
      )}
    </div>
  );
}

/* ── Friends (Followers) / Following ─────────────────────────────────── */

export function FollowListWidget({
  entries,
  emptyText,
  onNavigate,
}: {
  entries: FollowEntry[];
  emptyText: string;
  onNavigate?: (handle: string) => void;
}) {
  if (entries.length === 0) {
    return <div className="widget-empty">{emptyText}</div>;
  }
  return (
    <div className="follow-list">
      {entries.map((e) => (
        <button
          className="follow-row"
          key={e.did}
          onClick={() => onNavigate?.(e.handle)}
          aria-label={`View ${e.handle}`}
        >
          {e.avatar_url ? (
            <img className="fr-avatar" src={e.avatar_url} alt="" />
          ) : (
            <div className="fr-avatar fr-fallback">{avatarInitial(e.handle, e.display_name ?? undefined)}</div>
          )}
          <span className="fr-name">{e.display_name || e.handle}</span>
          <span className="fr-handle">{displayHandle(e.handle)}</span>
        </button>
      ))}
    </div>
  );
}

/* ── Interests tag list (shared by InterestWidget) ──────────────────── */

export function InterestTags({ interests }: { interests: string[] }) {
  if (interests.length === 0) return null;
  return (
    <div className="interest-tags">
      {interests.map((id) => (
        <span className="interest-tag" key={id}>{interestLabel(id)}</span>
      ))}
    </div>
  );
}
