/**
 * MobileProfileRender — mobile renderer (spec 7, REWORK from v1).
 * Below 900px the grid collapses to a single column; widgets stack in the
 * user's mobile order (independent of grid position — decision 2026-08-09).
 * Optional accordion grouping (About Me / My Posts / Connections / More)
 * from the v1 MobileProfileRender pattern; About Me + My Posts open by default.
 */
import { useState } from "react";
import type { Profile, ProfileWidget, WidgetTheme } from "../../lib/profile-types";
import { widgetDef } from "./widgetRegistry";
import { ProfileHeader } from "./ProfileHeader";
import { ProfileNav } from "./ProfileNav";
import { ProfileFeed } from "./ProfileFeed";
import { InterestWidget } from "./InterestWidget";
import { ProfileWall } from "./ProfileWall";
import { VisitorCounter } from "./VisitorCounter";
import {
  AboutWidget,
  AvatarNameWidget,
  BannerWidget,
  StatsWidget,
  StatusWidget,
  CustomLinksWidget,
  MusicPlayerWidget,
  PhotoGalleryWidget,
  FollowListWidget,
  type CustomLink,
  type MusicTrack,
  type GalleryPhoto,
} from "./widgets";

const GROUPS = [
  { id: "about", label: "About Me", icon: "🪪" },
  { id: "posts", label: "My Posts", icon: "📰" },
  { id: "connections", label: "Connections", icon: "👥" },
  { id: "more", label: "More", icon: "🎵" },
] as const;

type GroupId = (typeof GROUPS)[number]["id"];

interface Props {
  profile: Profile;
  layout: ProfileWidget[];
  themes: WidgetTheme[];
  editMode: boolean;
  followers: { did: string; handle: string; display_name: string | null; avatar_url: string | null }[];
  following: { did: string; handle: string; display_name: string | null; avatar_url: string | null }[];
  onLayoutChange: (layout: ProfileWidget[]) => void;
  /** Currently active nav page id/kind (drives nav highlight). */
  activeNav?: string;
  onEditProfile: () => void;
  onOpenComposer: () => void;
  onOpenImport: () => void;
  onNavigate: (target: string | ProfileNavItem) => void;
  onOpenProfile: (handle: string) => void;
  onInterestsChange: (interests: string[]) => void;
  onWidgetDataChange: (id: string, data: Record<string, unknown>) => void;
  onDeleteWidget: (id: string) => void;
  onOpenThemeEditor: (widget: ProfileWidget) => void;
  onOpenSections: () => void;
}

function MobileWidgetBody({
  widget,
  profile,
  editMode,
  followers,
  following,
  activeNav,
  onNavigate,
  onOpenProfile,
  onInterestsChange,
  onWidgetDataChange,
  onEditProfile,
  onOpenComposer,
  onOpenImport,
  onOpenSections,
}: {
  widget: ProfileWidget;
  profile: Profile;
  editMode: boolean;
  followers: Props["followers"];
  following: Props["following"];
  activeNav?: string;
  onNavigate: (target: string | ProfileNavItem) => void;
  onOpenProfile: (handle: string) => void;
  onInterestsChange: (interests: string[]) => void;
  onWidgetDataChange: (id: string, data: Record<string, unknown>) => void;
  onEditProfile: () => void;
  onOpenComposer: () => void;
  onOpenImport: () => void;
  onOpenSections: () => void;
}) {
  const data = widget.data ?? {};
  switch (widget.type) {
    case "profile_header":
      return (
        <ProfileHeader
          profile={profile}
          isOwn={profile.is_own}
          isFollowing={profile.is_following}
          editMode={editMode}
          onEditProfile={onEditProfile}
          onFollow={() => onNavigate("__follow__")}
          onOpenSections={onOpenSections}
        />
      );
    case "navigation":
      return (
        <ProfileNav
          items={(data.items as ProfileNavItem[]) ?? undefined}
          activeItem={activeNav ?? ""}
          isOwn={profile.is_own}
          onSelect={(item) => onNavigate(item)}
          onAddPage={(label, kind, url) => {
            const items = [...((data.items as ProfileNavItem[]) ?? [])];
            items.push({ id: `page-${Date.now()}`, label, type: "custom", pageKind: kind, url });
            onWidgetDataChange(widget.i, { ...data, items });
          }}
          onRemovePage={(id) => {
            const items = ((data.items as ProfileNavItem[]) ?? []).filter((it) => it.id !== id);
            onWidgetDataChange(widget.i, { ...data, items });
          }}
        />
      );
    case "posts":
      return (
        <ProfileFeed
          username={profile.username}
          isOwn={profile.is_own}
          onOpenComposer={onOpenComposer}
          onOpenImport={onOpenImport}
        />
      );
    case "interests":
      return <InterestWidget interests={profile.interests} isOwn={profile.is_own} onInterestsChange={onInterestsChange} />;
    case "friends":
      return <FollowListWidget entries={followers} emptyText="No followers yet" onNavigate={onOpenProfile} />;
    case "following":
      return <FollowListWidget entries={following} emptyText="Not following anyone yet" onNavigate={onOpenProfile} />;
    case "about":
      return <AboutWidget profile={profile} />;
    case "avatar_name":
      return <AvatarNameWidget profile={profile} />;
    case "banner":
      return <BannerWidget profile={profile} />;
    case "stats":
      return <StatsWidget profile={profile} onNavigate={onNavigate} />;
    case "status":
      return <StatusWidget profile={profile} />;
    case "custom_links":
      return (
        <CustomLinksWidget
          links={(data.links as CustomLink[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (links) => onWidgetDataChange(widget.i, { ...data, links }) : undefined}
        />
      );
    case "music_player":
      return (
        <MusicPlayerWidget
          tracks={(data.tracks as MusicTrack[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (tracks) => onWidgetDataChange(widget.i, { ...data, tracks }) : undefined}
        />
      );
    case "photo_gallery":
      return (
        <PhotoGalleryWidget
          photos={(data.photos as GalleryPhoto[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (photos) => onWidgetDataChange(widget.i, { ...data, photos }) : undefined}
        />
      );
    case "visitor_counter":
      return <VisitorCounter profile={profile} />;
    case "wall":
      return <ProfileWall username={profile.username} isOwn={profile.is_own} />;
    default:
      return <div className="widget-empty">Unknown widget: {widget.type}</div>;
  }
}

export interface ProfileNavItem {
  id: string;
  label: string;
  type: "default" | "custom";
  pageKind?: "profile" | "followers" | "following" | "blog" | "gallery" | "link";
  url?: string;
}

export function MobileProfileRender({
  profile,
  layout,
  themes,
  editMode,
  followers,
  following,
  onLayoutChange,
  activeNav,
  onEditProfile,
  onOpenComposer,
  onOpenImport,
  onNavigate,
  onOpenProfile,
  onInterestsChange,
  onWidgetDataChange,
  onDeleteWidget,
  onOpenThemeEditor,
  onOpenSections,
}: Props) {
  const [openGroups, setOpenGroups] = useState<Set<GroupId>>(new Set(["about", "posts"]));

  const toggleGroup = (id: GroupId) => {
    setOpenGroups((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const move = (index: number, dir: -1 | 1) => {
    const target = index + dir;
    if (target < 0 || target >= layout.length) return;
    const next = [...layout];
    const [item] = next.splice(index, 1);
    if (!item) return;
    next.splice(target, 0, item);
    onLayoutChange(next);
  };

  const grouped = GROUPS.map((g) => ({
    group: g,
    widgets: layout.filter((w) => widgetDef(w.type)?.mobileGroup === g.id),
  })).filter((g) => g.widgets.length > 0);

  return (
    <div className="mobile-profile">
      {grouped.map(({ group, widgets }) => {
        const open = openGroups.has(group.id);
        return (
          <div className="mobile-group" key={group.id}>
            <button className="mobile-group-header" onClick={() => toggleGroup(group.id)} aria-expanded={open}>
              <span>{group.icon} {group.label}</span>
              <span className="mobile-group-chevron">{open ? "▾" : "▸"}</span>
            </button>
            {open && (
              <div className="mobile-group-body">
                {widgets.map((w, idx) => {
                  const def = widgetDef(w.type);
                  const theme = themes.find((t) => t.id === w.theme_id);
                  const style: Record<string, string> = theme
                    ? {
                        background: theme.background,
                        borderColor: theme.border_color,
                        borderRadius: `${theme.border_radius}px`,
                        color: theme.text_color,
                        fontFamily: theme.font_family,
                        padding: `${theme.padding}px`,
                        boxShadow: theme.shadow,
                      }
                    : {};
                  return (
                    <div className="mobile-widget" key={w.i} style={style}>
                      <div className="widget-header">
                        <span className="widget-title">{def?.icon ?? "🧩"} {def?.label ?? w.type}</span>
                        {editMode && (
                          <span className="widget-controls">
                            <button className="widget-ctl" onClick={() => move(idx, -1)} aria-label="Move up">↑</button>
                            <button className="widget-ctl" onClick={() => move(idx, 1)} aria-label="Move down">↓</button>
                            {def?.configurable && (
                              <button className="widget-ctl" onClick={() => onOpenThemeEditor(w)} aria-label="Theme this widget">⚙</button>
                            )}
                            <button className="widget-ctl" onClick={() => onDeleteWidget(w.i)} aria-label="Delete widget">✕</button>
                          </span>
                        )}
                      </div>
                      <div className="widget-body">
                        <MobileWidgetBody
                          widget={w}
                          profile={profile}
                          editMode={editMode}
                          followers={followers}
                          following={following}
                          activeNav={activeNav}
                          onNavigate={onNavigate}
                          onOpenProfile={onOpenProfile}
                          onInterestsChange={onInterestsChange}
                          onWidgetDataChange={onWidgetDataChange}
                          onEditProfile={onEditProfile}
                          onOpenComposer={onOpenComposer}
                          onOpenImport={onOpenImport}
                          onOpenSections={onOpenSections}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
