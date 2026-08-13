/**
 * ProfileGrid — the 20-col drag/resize engine (spec 4.5, FR-9).
 * react-grid-layout 2.x hooks API: useContainerWidth + useResponsiveLayout +
 * useGridLayout + GridItem. Kept settings: 20 cols, rowHeight 10, margin 16,
 * compactType=null (noCompactor), preventCollision — widgets stay where
 * placed, no auto-compaction. Draggable/resizable only in edit mode.
 * Theme resolution per widget → CSS variables (v1 mapping kept).
 */
import { useCallback, useMemo } from "react";
import { GridItem, useContainerWidth, useGridLayout, useResponsiveLayout, noCompactor } from "react-grid-layout";
import "react-grid-layout/css/styles.css";
import "react-resizable/css/styles.css";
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

export interface GridCallbacks {
  onEditProfile: () => void;
  onOpenComposer: () => void;
  onOpenImport: () => void;
  onNavigate: (page: string) => void;
  onOpenProfile: (handle: string) => void;
  onInterestsChange: (interests: string[]) => void;
  onWidgetDataChange: (id: string, data: Record<string, unknown>) => void;
  onDeleteWidget: (id: string) => void;
  onOpenThemeEditor: (widget: ProfileWidget) => void;
  onOpenSections: () => void;
}

interface Props {
  profile: Profile;
  layout: ProfileWidget[];
  themes: WidgetTheme[];
  editMode: boolean;
  preview: boolean;
  followers: { did: string; handle: string; display_name: string | null; avatar_url: string | null }[];
  following: { did: string; handle: string; display_name: string | null; avatar_url: string | null }[];
  onLayoutChange: (layout: ProfileWidget[]) => void;
  callbacks: GridCallbacks;
}

export interface ProfileNavItem {
  id: string;
  label: string;
  type: "default" | "custom";
  pageKind?: "profile" | "followers" | "following" | "blog" | "gallery" | "link";
  url?: string;
}

/** Map a widget theme to CSS custom properties (v1 mapping kept). */
function themeVars(theme: WidgetTheme | undefined): Record<string, string> {
  if (!theme) return {};
  return {
    "--widget-bg": theme.background,
    "--widget-border": theme.border_color,
    "--widget-radius": `${theme.border_radius}px`,
    "--widget-text": theme.text_color,
    "--widget-font": theme.font_family,
    "--widget-padding": `${theme.padding}px`,
    "--widget-shadow": theme.shadow,
  };
}

function WidgetBody({
  widget,
  profile,
  editMode,
  followers,
  following,
  callbacks,
}: {
  widget: ProfileWidget;
  profile: Profile;
  editMode: boolean;
  followers: Props["followers"];
  following: Props["following"];
  callbacks: GridCallbacks;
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
          onEditProfile={callbacks.onEditProfile}
          onFollow={() => callbacks.onNavigate("__follow__")}
          onOpenSections={callbacks.onOpenSections}
        />
      );
    case "navigation":
      return (
        <ProfileNav
          items={(data.items as ProfileNavItem[]) ?? undefined}
          activeItem=""
          isOwn={profile.is_own}
          onSelect={(page) => callbacks.onNavigate(page)}
          onAddPage={(label, kind) => {
            const items = [...((data.items as ProfileNavItem[]) ?? [])];
            items.push({ id: `page-${Date.now()}`, label, type: "custom", pageKind: kind });
            callbacks.onWidgetDataChange(widget.i, { ...data, items });
          }}
          onRemovePage={(id) => {
            const items = ((data.items as ProfileNavItem[]) ?? []).filter((it) => it.id !== id);
            callbacks.onWidgetDataChange(widget.i, { ...data, items });
          }}
        />
      );
    case "posts":
      return (
        <ProfileFeed
          username={profile.username}
          isOwn={profile.is_own}
          onOpenComposer={callbacks.onOpenComposer}
          onOpenImport={callbacks.onOpenImport}
        />
      );
    case "interests":
      return (
        <InterestWidget
          interests={profile.interests}
          isOwn={profile.is_own}
          onInterestsChange={callbacks.onInterestsChange}
        />
      );
    case "friends":
      return <FollowListWidget entries={followers} emptyText="No followers yet" onNavigate={callbacks.onOpenProfile} />;
    case "following":
      return <FollowListWidget entries={following} emptyText="Not following anyone yet" onNavigate={callbacks.onOpenProfile} />;
    case "about":
      return <AboutWidget profile={profile} />;
    case "avatar_name":
      return <AvatarNameWidget profile={profile} />;
    case "banner":
      return <BannerWidget profile={profile} />;
    case "stats":
      return <StatsWidget profile={profile} onNavigate={callbacks.onNavigate} />;
    case "status":
      return <StatusWidget profile={profile} />;
    case "custom_links":
      return (
        <CustomLinksWidget
          links={(data.links as CustomLink[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (links) => callbacks.onWidgetDataChange(widget.i, { ...data, links }) : undefined}
        />
      );
    case "music_player":
      return (
        <MusicPlayerWidget
          tracks={(data.tracks as MusicTrack[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (tracks) => callbacks.onWidgetDataChange(widget.i, { ...data, tracks }) : undefined}
        />
      );
    case "photo_gallery":
      return (
        <PhotoGalleryWidget
          photos={(data.photos as GalleryPhoto[]) ?? []}
          isOwn={profile.is_own}
          onChange={editMode ? (photos) => callbacks.onWidgetDataChange(widget.i, { ...data, photos }) : undefined}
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

export function ProfileGrid({
  profile,
  layout,
  themes,
  editMode,
  preview,
  followers,
  following,
  onLayoutChange,
  callbacks,
}: Props) {
  const { width, containerRef } = useContainerWidth();
  const draggable = editMode && !preview;

  // Desktop (lg/md): 20 cols, free placement. Mobile (sm): 1 col stack.
  const responsiveLayouts = useMemo(
    () => ({
      lg: layout.map((w) => ({ i: w.i, x: w.x, y: w.y, w: w.w, h: w.h })),
      md: layout.map((w) => ({ i: w.i, x: w.x, y: w.y, w: w.w, h: w.h })),
      sm: layout.map((w, idx) => ({ i: w.i, x: 0, y: idx, w: 1, h: w.h })),
    }),
    [layout],
  );

  const { layout: activeLayout, cols } = useResponsiveLayout({
    width,
    breakpoints: { lg: 1200, md: 900, sm: 0 },
    cols: { lg: 20, md: 20, sm: 1 },
    layouts: responsiveLayouts,
    compactor: noCompactor,
  });

  const { layout: gridLayout, onDragStart, onDrag, onDragStop, onResizeStart, onResize, onResizeStop } =
    useGridLayout({
      layout: activeLayout,
      cols,
      preventCollision: true,
      compactor: noCompactor,
      onLayoutChange: (next) => {
        const nextWidgets = layout.map((w) => {
          const found = next.find((l) => l.i === w.i);
          return found ? { ...w, x: found.x, y: found.y, w: found.w, h: found.h } : w;
        });
        onLayoutChange(nextWidgets);
      },
    });

  const handleDragStop = useCallback(
    (i: string, x: number, y: number) => {
      onDragStop(i, x, y);
    },
    [onDragStop],
  );

  const handleResizeStop = useCallback(
    (i: string, w: number, h: number) => {
      onResizeStop(i, w, h);
    },
    [onResizeStop],
  );

  const handleResize = useCallback(
    (i: string, w: number, h: number) => {
      onResize(i, w, h);
    },
    [onResize],
  );

  return (
    <div className={`profile-grid${editMode ? " editing" : ""}${preview ? " preview" : ""}`}>
      <div className="profile-grid-inner" ref={containerRef}>
        {gridLayout.map((item) => {
          const w = layout.find((x) => x.i === item.i);
          if (!w) return null;
          const def = widgetDef(w.type);
          const theme = themes.find((t) => t.id === w.theme_id);
          return (
            <GridItem
              key={w.i}
              i={w.i}
              x={item.x}
              y={item.y}
              w={item.w}
              h={item.h}
              cols={cols}
              containerWidth={width}
              margin={[16, 16]}
              containerPadding={[0, 0]}
              rowHeight={10}
              maxRows={Infinity}
              isDraggable={draggable}
              isResizable={draggable}
              isBounded={false}
              onDragStart={onDragStart}
              onDrag={onDrag}
              onDragStop={handleDragStop}
              onResizeStart={onResizeStart}
              onResize={handleResize}
              onResizeStop={handleResizeStop}
              className={`profile-widget widget-${w.type}`}
              style={themeVars(theme)}
            >
              <div className="widget-inner" data-tour={w.type === "interests" ? "interests" : undefined}>
                <div className="widget-header">
                  <span className="widget-title">{def?.icon ?? "🧩"} {def?.label ?? w.type}</span>
                  {draggable && (
                    <span className="widget-controls">
                      {def?.configurable && (
                        <button className="widget-ctl" onClick={() => callbacks.onOpenThemeEditor(w)} aria-label="Theme this widget">⚙</button>
                      )}
                      <button className="widget-ctl" onClick={() => callbacks.onDeleteWidget(w.i)} aria-label="Delete widget">✕</button>
                    </span>
                  )}
                </div>
                <div className="widget-body">
                  <WidgetBody
                    widget={w}
                    profile={profile}
                    editMode={editMode}
                    followers={followers}
                    following={following}
                    callbacks={callbacks}
                  />
                </div>
              </div>
            </GridItem>
          );
        })}
      </div>
    </div>
  );
}
