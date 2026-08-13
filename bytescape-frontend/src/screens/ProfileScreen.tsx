/**
 * ProfileScreen — the customizable profile home (spec 4.1, REWORK).
 * Resolves the profile by handle, holds profile state, chooses view vs edit
 * mode, lays out columns, switches nav pages. One responsive tree instead of
 * the v1 three near-identical branches (R-1); the retained stack patterns
 * (useState/useEffect, localStorage caching, custom DOM event bus) are kept.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useLocation, useNavigate, useParams } from "react-router-dom";
import type {
  Profile,
  ProfileWidget,
  WidgetTheme,
  ProfileEditInput,
  FollowEntry,
  NavItem,
} from "../lib/profile-types";
import {
  fetchProfile,
  fetchMyProfile,
  updateMyProfile,
  followProfile,
  unfollowProfile,
  fetchFollowers,
  fetchFollowing,
} from "../lib/profile-api";
import { defaultLayout, defaultThemes, WIDGET_REGISTRY, widgetDef, themePreset } from "../components/profile/widgetRegistry";
import { applyThemeClass, applyCustomCss, clearThemeClass, clearCustomCss, setEditChrome } from "../lib/theme";
import { ProfileGrid } from "../components/profile/ProfileGrid";
import { MobileProfileRender } from "../components/profile/MobileProfileRender";
import { ProfileEditForm } from "../components/profile/ProfileEditForm";
import { WidgetThemeEditor } from "../components/profile/WidgetThemeEditor";
import { FollowListWidget } from "../components/profile/widgets";
import { showToast } from "../components/shared/Toast";
import { BlogPage, GalleryPage, LinkPage } from "../components/profile/CustomPages";

type Status = "loading" | "error" | "ready";
type Mode = "view" | "edit" | "preview";
type Page = "profile" | "followers" | "following" | "blog" | "gallery" | "link";

/** Resolve the active nav page from the route path. Custom pages are
 *  addressable URLs (`/@handle/blog`, `/@handle/gallery`,
 *  `/@handle/link/{pageId}`) so they deep-link and route correctly. */
function pageFromLocation(pathname: string): { page: Page; linkId?: string } {
  const segs = pathname.split("/").filter(Boolean);
  if (segs.length < 2) return { page: "profile" };
  switch (segs[1]) {
    case "followers":
      return { page: "followers" };
    case "following":
      return { page: "following" };
    case "blog":
      return { page: "blog" };
    case "gallery":
      return { page: "gallery" };
    case "link":
      return { page: "link", linkId: segs[2] };
    default:
      return { page: "profile" };
  }
}

/**
 * ProfileScreen — the customizable profile home (FR-9). Renders for any
 * viewer: the server derives `is_own` / `is_following` from the optional
 * Bearer token, so anonymous visitors get the read-only public profile and
 * signed-in owners get edit affordances.
 */
export function ProfileScreen() {
  const { handle = "" } = useParams<{ handle: string }>();
  const navigate = useNavigate();
  const location = useLocation();
  const { page: activePage, linkId: activeLinkId } = pageFromLocation(location.pathname);

  const [profile, setProfile] = useState<Profile | null>(null);
  const [status, setStatus] = useState<Status>("loading");
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("view");
  const [layout, setLayout] = useState<ProfileWidget[]>([]);
  const [themes, setThemes] = useState<WidgetTheme[]>([]);
  const [dirty, setDirty] = useState(false);
  const [followers, setFollowers] = useState<FollowEntry[]>([]);
  const [following, setFollowing] = useState<FollowEntry[]>([]);
  const [editOpen, setEditOpen] = useState(false);
  const [themeEditorFor, setThemeEditorFor] = useState<ProfileWidget | null>(null);
  const [sectionsOpen, setSectionsOpen] = useState(false);
  const [sectionsDraft, setSectionsDraft] = useState<{ key: string; label: string; value: string; icon?: string }[]>([]);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [composerOpen, setComposerOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [importing, setImporting] = useState(false);
  const [followBusy, setFollowBusy] = useState(false);
  const savedRef = useRef<{ layout: ProfileWidget[]; themes: WidgetTheme[] } | null>(null);

  const isOwn = profile?.is_own ?? false;
  const isMobile = useMediaQuery("(max-width: 900px)");

  // ── Load ────────────────────────────────────────────────────────────
  const load = useCallback(async () => {
    setStatus("loading");
    setError(null);
    try {
      const p = handle
        ? await fetchProfile(handle)
        : await fetchMyProfile();
      setProfile(p);
      const savedLayout = p.widget_layout && p.widget_layout.length > 0 ? p.widget_layout : defaultLayout();
      const savedThemes = p.widget_themes && p.widget_themes.length > 0 ? p.widget_themes : defaultThemes();
      setLayout(savedLayout);
      setThemes(savedThemes);
      savedRef.current = { layout: savedLayout, themes: savedThemes };
      setDirty(false);
      setMode("view");
      if (p.is_own) {
        void fetchFollowers(p.username).then(setFollowers).catch(() => {});
        void fetchFollowing(p.username).then(setFollowing).catch(() => {});
      }
      setStatus("ready");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load profile");
      setStatus("error");
    }
  }, [handle]);

  useEffect(() => {
    void load();
  }, [load]);

  // Retained event bus: profile updated elsewhere → reload.
  useEffect(() => {
    const handler = () => void load();
    document.addEventListener("bytescape:profileUpdated", handler);
    return () => document.removeEventListener("bytescape:profileUpdated", handler);
  }, [load]);

  // ── Theme + custom CSS (BYTES-54, R-10) ───────────────────────────
  // Visiting any profile renders that profile owner's theme + custom CSS
  // (visitor's own theme never overrides). The app-wide scope is handled by
  // ThemeRoot in App.tsx for non-profile routes; on unmount we clear so the
  // next screen re-applies its own appearance without a stale theme.
  useEffect(() => {
    if (!profile) return;
    const name =
      profile.theme && typeof profile.theme.name === "string" ? profile.theme.name : null;
    const preset = themePreset(name);
    applyThemeClass(preset?.id ?? null);
    applyCustomCss(profile.custom_css);
    return () => {
      clearThemeClass();
      clearCustomCss();
    };
  }, [profile]);

  // ── Edit-chrome guard (custom CSS is scoped under body:not(.bs-edit-mode)) ─
  // True while editing or any editor modal is open, so custom CSS can never
  // style the toolbar, theme editor, palette, or edit modals. Preview mode is
  // NOT edit chrome — it renders the final result with custom CSS applied.
  const chromeOpen =
    mode === "edit" ||
    editOpen ||
    themeEditorFor !== null ||
    sectionsOpen ||
    paletteOpen ||
    confirmDelete !== null ||
    composerOpen ||
    importOpen;
  useEffect(() => {
    setEditChrome(chromeOpen);
    return () => setEditChrome(false);
  }, [chromeOpen]);

  // ── Follow (optimistic with rollback, spec 6.1) ────────────────────
  const handleFollow = useCallback(async () => {
    if (!profile || followBusy) return;
    const wasFollowing = profile.is_following;
    setFollowBusy(true);
    setProfile((prev) =>
      prev
        ? {
            ...prev,
            is_following: !wasFollowing,
            stats: {
              ...prev.stats,
              followers: prev.stats.followers + (wasFollowing ? -1 : 1),
            },
          }
        : prev,
    );
    try {
      if (wasFollowing) await unfollowProfile(profile.username);
      else await followProfile(profile.username);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "";
      // FR-9: anonymous visitors may view profiles; following requires a session.
      if (/login required/i.test(msg)) {
        navigate("/login");
        return;
      }
      // Rollback
      setProfile((prev) =>
        prev
          ? {
              ...prev,
              is_following: wasFollowing,
              stats: {
                ...prev.stats,
                followers: prev.stats.followers + (wasFollowing ? 1 : -1),
              },
            }
          : prev,
      );
      showToast(err instanceof Error ? err.message : "Follow failed", "error");
    } finally {
      setFollowBusy(false);
    }
  }, [profile, followBusy]);

  // ── Save (spec 6.3 step 8: PUT /api/profile/me, v1 path) ───────────
  const save = useCallback(async () => {
    if (!profile) return;
    try {
      const updated = await updateMyProfile({
        widget_layout: layout,
        widget_themes: themes,
      });
      setProfile(updated);
      savedRef.current = { layout, themes };
      setDirty(false);
      setMode("view");
      showToast("Profile saved");
      document.dispatchEvent(new CustomEvent("bytescape:profileUpdated"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Save failed", "error");
    }
  }, [profile, layout, themes]);

  const reset = useCallback(() => {
    if (savedRef.current) {
      setLayout(savedRef.current.layout);
      setThemes(savedRef.current.themes);
    }
    setDirty(false);
    setMode("view");
  }, []);

  const cancelEdit = useCallback(() => {
    if (dirty) {
      const ok = window.confirm("Discard unsaved changes?");
      if (!ok) return;
    }
    reset();
  }, [dirty, reset]);

  // ── Identity save (ProfileEditForm) ────────────────────────────────
  const handleIdentitySave = useCallback(
    async (input: ProfileEditInput) => {
      if (!profile) return;
      const updated = await updateMyProfile(input);
      setProfile(updated);
      setEditOpen(false);
      showToast("Profile updated");
      document.dispatchEvent(new CustomEvent("bytescape:profileUpdated"));
      document.dispatchEvent(new CustomEvent("bytescape:interestsUpdated"));
    },
    [profile],
  );

  // ── Interests (spec 6.7) ────────────────────────────────────────────
  const handleInterestsChange = useCallback(
    async (interests: string[]) => {
      if (!profile) return;
      try {
        const updated = await updateMyProfile({ interests });
        setProfile(updated);
        document.dispatchEvent(new CustomEvent("bytescape:interestsUpdated"));
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Failed to save interests", "error");
      }
    },
    [profile],
  );

  // ── Widget ops (edit mode) ─────────────────────────────────────────
  const handleLayoutChange = useCallback((next: ProfileWidget[]) => {
    setLayout(next);
    setDirty(true);
  }, []);

  const handleWidgetDataChange = useCallback((id: string, data: Record<string, unknown>) => {
    setLayout((prev) => prev.map((w) => (w.i === id ? { ...w, data } : w)));
    setDirty(true);
  }, []);

  const handleDeleteWidget = useCallback(
    (id: string) => {
      const w = layout.find((x) => x.i === id);
      const def = w ? widgetDef(w.type) : undefined;
      if (def?.confirmDelete) {
        setConfirmDelete(id);
        return;
      }
      setLayout((prev) => prev.filter((x) => x.i !== id));
      setDirty(true);
    },
    [layout],
  );

  const handleAddWidget = useCallback(
    (type: string) => {
      const def = widgetDef(type);
      if (!def) return;
      const maxY = layout.reduce((m, w) => Math.max(m, w.y + w.h), 0);
      const id = `${type}-${Date.now()}`;
      setLayout((prev) => [
        ...prev,
        { i: id, x: 0, y: maxY, w: def.defaultSize.w, h: def.defaultSize.h, type },
      ]);
      setDirty(true);
      setPaletteOpen(false);
    },
    [layout],
  );

  const handleThemeSave = useCallback(
    (theme: WidgetTheme) => {
      if (!themeEditorFor) return;
      const existing = themes.find((t) => t.id === theme.id);
      const nextThemes = existing
        ? themes.map((t) => (t.id === theme.id ? theme : t))
        : [...themes, theme];
      setThemes(nextThemes);
      setLayout((prev) =>
        prev.map((w) => (w.i === themeEditorFor.i ? { ...w, theme_id: theme.id } : w)),
      );
      setDirty(true);
      setThemeEditorFor(null);
    },
    [themes, themeEditorFor],
  );

  const handleApplyThemeToAll = useCallback(
    (theme: WidgetTheme) => {
      const existing = themes.find((t) => t.id === theme.id);
      const nextThemes = existing
        ? themes.map((t) => (t.id === theme.id ? theme : t))
        : [...themes, theme];
      setThemes(nextThemes);
      setLayout((prev) => prev.map((w) => ({ ...w, theme_id: theme.id })));
      setDirty(true);
      setThemeEditorFor(null);
    },
    [themes],
  );

  const handleSectionsSave = useCallback(() => {
    if (!profile) return;
    const custom = sectionsDraft.filter((f) => !f.key.startsWith("builtin_"));
    const builtin = sectionsDraft.filter((f) => f.key.startsWith("builtin_"));
    const merged = [...builtin, ...custom];
    void updateMyProfile({ custom_profile_fields: merged })
      .then((updated) => {
        setProfile(updated);
        setSectionsOpen(false);
        showToast("Sections updated");
      })
      .catch((err) => showToast(err instanceof Error ? err.message : "Failed to save sections", "error"));
  }, [profile, sectionsDraft]);

  // ── Import (tour step 2 target) ────────────────────────────────────
  const handleImport = useCallback(async () => {
    if (!importText.trim() || importing) return;
    setImporting(true);
    try {
      // v2 import pipeline is a follow-up story; this seeds the archive index
      // so the tour's import step has a real end-to-end effect.
      const resp = await fetch("/api/feed/post", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: importText.trim() }),
      });
      if (!resp.ok) throw new Error("Import failed");
      setImportOpen(false);
      setImportText("");
      showToast("Archive imported — posts added to your feed");
      document.dispatchEvent(new CustomEvent("bytescape:refreshFeed"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Import failed", "error");
    } finally {
      setImporting(false);
    }
  }, [importText, importing]);

  // ── Render ─────────────────────────────────────────────────────────
  if (status === "loading") {
    return (
      <div className="profile-screen">
        <div className="profile-skeleton">
          <div className="skeleton profile-skel-banner" />
          <div className="profile-skel-row">
            <div className="skeleton profile-skel-avatar" />
            <div className="profile-skel-lines">
              <div className="skeleton profile-skel-name" />
              <div className="skeleton profile-skel-handle" />
            </div>
          </div>
          <div className="skeleton profile-skel-card" />
          <div className="skeleton profile-skel-card" />
          <div className="skeleton profile-skel-card" />
        </div>
      </div>
    );
  }

  if (status === "error" || !profile) {
    return (
      <div className="profile-screen">
        <div className="feed-empty">
          <div className="fe-icon">👻</div>
          <div className="fe-title">Profile not found</div>
          <div className="fe-desc">{error ?? "Check the handle and try again."}</div>
          <button className="fe-retry" onClick={() => void load()}>Retry</button>
        </div>
      </div>
    );
  }

  // Custom nav pages live in the nav widget's data (app DB, spec 4.2/6.6).
  const navItems: NavItem[] = (() => {
    const nav = layout.find((w) => w.type === "navigation");
    const items = nav?.data?.items;
    return Array.isArray(items) ? (items as NavItem[]) : [];
  })();

  const profileBase = `/@${profile.username}`;
  const pageUrl = (page: string) => (page === "profile" ? profileBase : `${profileBase}/${page}`);
  const navItemUrl = (item: NavItem) =>
    item.pageKind === "link" ? `${profileBase}/link/${item.id}` : pageUrl(item.pageKind ?? "profile");

  const handleNavigate = (target: string | NavItem) => {
    if (typeof target === "string") {
      if (target === "__follow__") {
        void handleFollow();
        return;
      }
      navigate(pageUrl(target));
      return;
    }
    navigate(navItemUrl(target));
  };

  const activeNavKey = activePage === "link" ? (activeLinkId ?? "") : activePage;

  const gridCallbacks = {
    onEditProfile: () => setEditOpen(true),
    onOpenComposer: () => setComposerOpen(true),
    onOpenImport: () => setImportOpen(true),
    onNavigate: handleNavigate,
    onOpenProfile: (h: string) => navigate(`/@${h}`),
    onInterestsChange: (interests: string[]) => void handleInterestsChange(interests),
    onWidgetDataChange: handleWidgetDataChange,
    onDeleteWidget: handleDeleteWidget,
    onOpenThemeEditor: (w: ProfileWidget) => setThemeEditorFor(w),
    onOpenSections: () => {
      const fields = profile.custom_profile_fields ?? [];
      setSectionsDraft(fields.length > 0 ? fields : []);
      setSectionsOpen(true);
    },
  };

  const linkItem = activePage === "link" ? navItems.find((it) => it.id === activeLinkId) : undefined;

  const renderPage = () => {
    if (activePage === "followers") {
      return (
        <div className="profile-fullpage">
          <div className="widget-header"><span className="widget-title">👥 Followers</span></div>
          <FollowListWidget entries={followers} emptyText="No followers yet" onNavigate={(h) => navigate(`/@${h}`)} />
        </div>
      );
    }
    if (activePage === "following") {
      return (
        <div className="profile-fullpage">
          <div className="widget-header"><span className="widget-title">👤 Following</span></div>
          <FollowListWidget entries={following} emptyText="Not following anyone yet" onNavigate={(h) => navigate(`/@${h}`)} />
        </div>
      );
    }
    if (activePage === "blog") {
      return (
        <BlogPage
          username={profile.username}
          isOwn={isOwn}
          onOpenComposer={() => setComposerOpen(true)}
          onOpenImport={() => setImportOpen(true)}
        />
      );
    }
    if (activePage === "gallery") {
      return <GalleryPage username={profile.username} />;
    }
    if (activePage === "link") {
      if (!linkItem?.url) {
        return (
          <div className="profile-fullpage">
            <div className="widget-header"><span className="widget-title">🔗 Custom link</span></div>
            <div className="widget-empty">This link page no longer exists.</div>
          </div>
        );
      }
      return (
        <LinkPage
          item={linkItem}
          isOwn={isOwn}
          editMode={mode === "edit"}
          onUpdateUrl={(url) => {
            if (!linkItem) return;
            const next = navItems.map((it) => (it.id === linkItem.id ? { ...it, url } : it));
            setLayout((prev) => prev.map((w) => (w.type === "navigation" ? { ...w, data: { ...w.data, items: next } } : w)));
            setDirty(true);
          }}
        />
      );
    }
    return null;
  };

  return (
    <div className="profile-screen">
      {/* Toolbar (own profile only, spec 4.5) */}
      {isOwn && (
        <div className={`profile-toolbar${mode !== "view" ? " editing" : ""}`}>
          {mode === "view" ? (
            <button className="pt-edit" onClick={() => setMode("edit")} data-tour="edit-profile" aria-label="Edit profile">
              ✏️ Edit Profile
            </button>
          ) : (
            <>
              <button className="pt-preview" onClick={() => setMode(mode === "preview" ? "edit" : "preview")} aria-label="Toggle preview">
                👁 {mode === "preview" ? "Edit" : "Preview"}
              </button>
              <button className="pt-add" onClick={() => setPaletteOpen(true)} aria-label="Add widget">
                + Add Widget
              </button>
              <button className="pt-reset" onClick={reset} aria-label="Reset layout">🔄 Reset</button>
              <span className="pt-spacer" />
              <button className="pt-save" onClick={() => void save()} disabled={!dirty} aria-label="Save layout">
                💾 Save
              </button>
              <button className="pt-cancel" onClick={cancelEdit} aria-label="Cancel editing">Cancel</button>
            </>
          )}
        </div>
      )}

      {renderPage() ?? (
        isMobile ? (
          <MobileProfileRender
            profile={profile}
            layout={layout}
            themes={themes}
            editMode={mode === "edit" || mode === "preview"}
            followers={followers}
            following={following}
            onLayoutChange={handleLayoutChange}
            activeNav={activeNavKey}
            onEditProfile={() => setEditOpen(true)}
            onOpenComposer={() => setComposerOpen(true)}
            onOpenImport={() => setImportOpen(true)}
            onNavigate={handleNavigate}
            onOpenProfile={(h) => navigate(`/@${h}`)}
            onInterestsChange={(i) => void handleInterestsChange(i)}
            onWidgetDataChange={handleWidgetDataChange}
            onDeleteWidget={handleDeleteWidget}
            onOpenThemeEditor={(w) => setThemeEditorFor(w)}
            onOpenSections={() => {
              const fields = profile.custom_profile_fields ?? [];
              setSectionsDraft(fields.length > 0 ? fields : []);
              setSectionsOpen(true);
            }}
          />
        ) : (
          <div className="profile-layout">
            <ProfileGrid
              profile={profile}
              layout={layout}
              themes={themes}
              editMode={mode === "edit" || mode === "preview"}
              preview={mode === "preview"}
              followers={followers}
              following={following}
              onLayoutChange={handleLayoutChange}
              activeNav={activeNavKey}
              callbacks={gridCallbacks}
            />
          </div>
        )
      )}

      {/* Palette */}
      {paletteOpen && (
        <div className="palette-overlay" onClick={(e) => { if (e.target === e.currentTarget) setPaletteOpen(false); }}>
          <div className="palette" role="dialog" aria-label="Add widget">
            <div className="palette-header">
              <span className="palette-title">+ Add Widget</span>
              <button className="palette-close" onClick={() => setPaletteOpen(false)} aria-label="Close">✕</button>
            </div>
            <div className="palette-grid">
              {WIDGET_REGISTRY.map((def) => (
                <button className="palette-item" key={def.id} onClick={() => handleAddWidget(def.id)}>
                  <span className="palette-icon">{def.icon}</span>
                  <span className="palette-label">{def.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* Delete confirm */}
      {confirmDelete && (
        <div className="delete-overlay">
          <div className="delete-popup">
            <h3>Delete widget?</h3>
            <div className="dp-item-name">{widgetDef(layout.find((w) => w.i === confirmDelete)?.type ?? "")?.label ?? "Widget"}</div>
            <div className="dp-warning">This removes its content from your profile.</div>
            <div className="dp-actions">
              <button className="dp-cancel" onClick={() => setConfirmDelete(null)}>Cancel</button>
              <button
                className="dp-confirm"
                onClick={() => {
                  setLayout((prev) => prev.filter((w) => w.i !== confirmDelete));
                  setDirty(true);
                  setConfirmDelete(null);
                }}
              >
                Delete
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Modals */}
      {editOpen && <ProfileEditForm profile={profile} onSave={handleIdentitySave} onClose={() => setEditOpen(false)} />}
      {themeEditorFor && (
        <WidgetThemeEditor
          theme={themes.find((t) => t.id === themeEditorFor.theme_id) ?? defaultThemes()[0]!}
          onSave={handleThemeSave}
          onApplyToAll={handleApplyThemeToAll}
          onClose={() => setThemeEditorFor(null)}
        />
      )}
      {sectionsOpen && (
        <div className="sections-overlay" onClick={(e) => { if (e.target === e.currentTarget) setSectionsOpen(false); }}>
          <div className="sections-modal" role="dialog" aria-label="Configure header sections">
            <div className="sections-header">
              <span className="sections-title">📝 Header Sections</span>
              <button className="sections-close" onClick={() => setSectionsOpen(false)} aria-label="Close">✕</button>
            </div>
            <div className="sections-body">
              {sectionsDraft.map((f, idx) => (
                <div className="section-row" key={`${f.key}-${idx}`}>
                  <input
                    value={f.label}
                    onChange={(e) => setSectionsDraft((prev) => prev.map((x, i) => (i === idx ? { ...x, label: e.target.value } : x)))}
                    aria-label="Section label"
                  />
                  <input
                    value={f.value}
                    onChange={(e) => setSectionsDraft((prev) => prev.map((x, i) => (i === idx ? { ...x, value: e.target.value } : x)))}
                    aria-label="Section value"
                  />
                  <button
                    className="section-del"
                    onClick={() => setSectionsDraft((prev) => prev.filter((_, i) => i !== idx))}
                    aria-label="Remove section"
                  >
                    ✕
                  </button>
                </div>
              ))}
              <button
                className="section-add"
                onClick={() => setSectionsDraft((prev) => [...prev, { key: `custom-${Date.now()}`, label: "", value: "" }])}
              >
                + Add custom section
              </button>
            </div>
            <div className="sections-actions">
              <button className="sections-cancel" onClick={() => setSectionsOpen(false)}>Cancel</button>
              <button className="sections-save" onClick={handleSectionsSave}>Save</button>
            </div>
          </div>
        </div>
      )}

      {/* Composer (tour step 2 target action) */}
      {composerOpen && (
        <div className="composer-overlay" onClick={(e) => { if (e.target === e.currentTarget) setComposerOpen(false); }}>
          <div className="composer-modal">
            <div className="composer-header">
              <span className="ch-title">✏️ New Post</span>
              <button className="ch-close" onClick={() => setComposerOpen(false)} aria-label="Close">✕</button>
            </div>
            <div className="composer-body">
              <textarea
                className="composer-textarea"
                placeholder="What's happening?"
                value={importText}
                onChange={(e) => setImportText(e.target.value)}
                aria-label="Post text"
                autoFocus
              />
            </div>
            <div className="composer-footer">
              <span className="composer-char-count">{importText.length}/300</span>
              <button
                className="composer-submit"
                onClick={() => void handleImport()}
                disabled={importing || !importText.trim()}
              >
                {importing ? "Posting..." : "Post"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Import modal (tour step 2 target) */}
      {importOpen && (
        <div className="composer-overlay" onClick={(e) => { if (e.target === e.currentTarget) setImportOpen(false); }}>
          <div className="composer-modal">
            <div className="composer-header">
              <span className="ch-title">📦 Import Archive</span>
              <button className="ch-close" onClick={() => setImportOpen(false)} aria-label="Close">✕</button>
            </div>
            <div className="composer-body">
              <p className="import-hint">
                Paste a post to import into your profile feed. Full GDPR archive upload ships in the import story.
              </p>
              <textarea
                className="composer-textarea"
                placeholder="Paste an old post…"
                value={importText}
                onChange={(e) => setImportText(e.target.value)}
                aria-label="Import text"
                autoFocus
              />
            </div>
            <div className="composer-footer">
              <button
                className="composer-submit"
                onClick={() => void handleImport()}
                disabled={importing || !importText.trim()}
              >
                {importing ? "Importing..." : "Import"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

/** Match a media query (used for the 900px mobile breakpoint). */
function useMediaQuery(query: string): boolean {
  const [matches, setMatches] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mql = window.matchMedia(query);
    const handler = (e: MediaQueryListEvent) => setMatches(e.matches);
    mql.addEventListener("change", handler);
    setMatches(mql.matches);
    return () => mql.removeEventListener("change", handler);
  }, [query]);
  return matches;
}
