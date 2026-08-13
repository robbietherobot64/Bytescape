/**
 * ProfileNav — old-school site nav and page switcher (spec 4.2).
 * It is a widget: placed left by default, movable/deletable like any other.
 * Default items (Profile/Followers/Following) are not removable; custom items
 * (Blog/Gallery/Custom Link) persist in the nav widget's data (app DB).
 */
import { useState } from "react";
import type { NavItem } from "../../lib/profile-types";

const DEFAULT_ITEMS: NavItem[] = [
  { id: "profile", label: "Profile", type: "default", icon: "👤", pageKind: "profile" },
  { id: "followers", label: "Followers", type: "default", icon: "👥", pageKind: "followers" },
  { id: "following", label: "Following", type: "default", icon: "👤", pageKind: "following" },
];

interface Props {
  items?: NavItem[];
  activeItem: string;
  isOwn: boolean;
  onSelect: (item: NavItem) => void;
  onAddPage: (label: string, kind: "blog" | "gallery" | "link", url?: string) => void;
  onRemovePage: (id: string) => void;
}

export function ProfileNav({ items, activeItem, isOwn, onSelect, onAddPage, onRemovePage }: Props) {
  const [adding, setAdding] = useState(false);
  const [label, setLabel] = useState("");
  const [kind, setKind] = useState<"blog" | "gallery" | "link">("blog");
  const [url, setUrl] = useState("");

  const all = [...DEFAULT_ITEMS, ...(items ?? [])];

  const create = () => {
    if (!label.trim()) return;
    if (kind === "link" && !url.trim()) return;
    onAddPage(label.trim(), kind, url.trim() || undefined);
    setLabel("");
    setUrl("");
    setKind("blog");
    setAdding(false);
  };

  return (
    <div className="profile-nav">
      <div className="profile-nav-title">🧭 Navigation</div>
      <div className="profile-nav-items">
        {all.map((item) => (
          <div
            className={`profile-nav-item${activeItem === item.id || activeItem === item.pageKind ? " active" : ""}`}
            key={item.id}
          >
            <button
              className="profile-nav-btn"
              onClick={() => onSelect(item)}
              aria-label={item.label}
            >
              <span className="nav-icon">{item.icon ?? "📄"}</span>
              <span className="nav-label">{item.label}</span>
            </button>
            {isOwn && item.type === "custom" && (
              <button
                className="nav-remove"
                onClick={() => onRemovePage(item.id)}
                aria-label={`Remove ${item.label}`}
              >
                ✕
              </button>
            )}
          </div>
        ))}
      </div>
      {isOwn && (
        <div className="profile-nav-add">
          {adding ? (
            <div className="nav-add-form">
              <input
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                placeholder="Page name"
                aria-label="Page name"
                autoFocus
              />
              <select value={kind} onChange={(e) => setKind(e.target.value as "blog" | "gallery" | "link")} aria-label="Page type">
                <option value="blog">Blog</option>
                <option value="gallery">Gallery</option>
                <option value="link">Custom Link</option>
              </select>
              {kind === "link" && (
                <input
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                  placeholder="https://example.com"
                  aria-label="Link URL"
                />
              )}
              <div className="nav-add-actions">
                <button className="nav-add-btn" onClick={create} aria-label="Create page">Create</button>
                <button className="nav-add-btn" onClick={() => setAdding(false)} aria-label="Cancel">Cancel</button>
              </div>
            </div>
          ) : (
            <button className="nav-add-toggle" onClick={() => setAdding(true)} aria-label="Add page">
              + Add page
            </button>
          )}
        </div>
      )}
    </div>
  );
}
