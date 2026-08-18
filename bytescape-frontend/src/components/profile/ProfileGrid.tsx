import { useCallback } from 'react';
import { Responsive, WidthProvider } from 'react-grid-layout/legacy';
import type { Layout } from 'react-grid-layout/legacy';
import type { ProfileData, Widget, WidgetTheme } from '../../utils/api';
import WidgetProfileHeader from './widgets/WidgetProfileHeader';
import WidgetNavigation from './widgets/WidgetNavigation';
import WidgetFriends from './widgets/WidgetFriends';
import WidgetFollowers from './widgets/WidgetFollowers';
import WidgetFollowing from './widgets/WidgetFollowing';
import WidgetMusicPlayer from './widgets/WidgetMusicPlayer';
import WidgetPhotoGallery from './widgets/WidgetPhotoGallery';
import WidgetCustomLinks from './widgets/WidgetCustomLinks';
import WidgetStatus from './widgets/WidgetStatus';
import WidgetInterests from './widgets/WidgetInterests';
import WidgetPosts from './widgets/WidgetPosts';
import WidgetStats from './widgets/WidgetStats';
import WidgetWall from './widgets/WidgetWall';
import type { NavItem } from './ProfileNav';

const GridLayout = WidthProvider(Responsive);

interface Props {
  widgets: Widget[];
  themes: WidgetTheme[];
  profile: ProfileData;
  editing: boolean;
  onViewProfile?: (username: string) => void;
  onDeleteWidget?: (id: string) => void;
  onOpenThemeEditor?: (widgetId: string) => void;
  onWidgetDataChange?: (widgetId: string, data: Record<string, unknown>) => void;
  editForm?: Record<string, unknown>;
  onEditFormChange?: (form: Record<string, unknown>) => void;
  onLayoutChange?: (newLayout: Widget[]) => void;
  navItems?: NavItem[];
  activeNav?: string;
  onNavSelect?: (id: string) => void;
  onAddPage?: (name: string, type: string) => void;
  onRemovePage?: (id: string) => void;
  /** Content to render in place of non-nav widgets when activeNav != 'profile' */
  navPageContent?: React.ReactNode;
}

function resolveTheme(themeId: string, themes: WidgetTheme[]): WidgetTheme | undefined {
  return themes.find(t => t.id === themeId);
}

export default function ProfileGrid({
  widgets,
  themes,
  profile,
  editing,
  onViewProfile,
  onDeleteWidget,
  onOpenThemeEditor,
  onWidgetDataChange,
  editForm,
  onEditFormChange,
  onLayoutChange,
  navItems,
  activeNav,
  onNavSelect,
  onAddPage,
  onRemovePage,
  navPageContent,
}: Props) {
  const showNavPage = activeNav && activeNav !== 'profile' && navPageContent;
  const navWidget = widgets.find(w => w.widget_type === 'navigation');

  // When showing a nav page, keep only the nav widget and add a synthetic
  // content widget that fills the remaining grid space. The nav stays in
  // place; only the content area swaps — old-school website navigation.
  const contentWidget: Widget = {
    id: '__nav_page__',
    widget_type: 'nav_page' as Widget['widget_type'],
    x: navWidget ? navWidget.x + navWidget.w : 4,
    y: 0,
    w: navWidget ? 20 - navWidget.x - navWidget.w : 16,
    h: navWidget ? navWidget.h : 50,
    data: {},
    theme_id: 'default',
  };
  const displayWidgets = showNavPage
    ? [navWidget!, contentWidget]
    : widgets;

  const mkLayout = (ws: Widget[], cols: number) =>
    ws.map(w => {
      const isStatic = w.widget_type === 'navigation' || w.id === '__nav_page__';
      return cols === 1
        ? { i: w.id, x: 0, y: w.y, w: 1, h: w.h, static: isStatic }
        : { i: w.id, x: w.x, y: w.y, w: w.w, h: w.h, static: isStatic };
    });
  const layouts = {
    lg: mkLayout(displayWidgets, 20),
    md: mkLayout(displayWidgets, 20),
    sm: displayWidgets.map(w => ({ i: w.id, x: 0, y: w.y, w: 1, h: w.h, static: w.widget_type === 'navigation' })),
    xs: displayWidgets.map(w => ({ i: w.id, x: 0, y: w.y, w: 1, h: w.h, static: w.widget_type === 'navigation' })),
    xxs: displayWidgets.map(w => ({ i: w.id, x: 0, y: w.y, w: 1, h: w.h, static: w.widget_type === 'navigation' })),
  };

  const handleLayoutChange = useCallback(
    (currentLayout: Layout) => {
      if (!onLayoutChange || showNavPage) return;
      const updated = widgets.map(w => {
        const found = currentLayout.find(l => l.i === w.id);
        if (found) {
          return { ...w, x: found.x, y: found.y, w: found.w, h: found.h };
        }
        return w;
      });
      onLayoutChange(updated);
    },
    [widgets, onLayoutChange, showNavPage]
  );

  return (
    <GridLayout
      className="profile-grid"
      layouts={layouts}
      breakpoints={{ lg: 1200, md: 996, sm: 768, xs: 480, xxs: 0 }}
      cols={{ lg: 20, md: 20, sm: 1, xs: 1, xxs: 1 }}
      rowHeight={10}
      compactType="vertical"
      preventCollision={false}
      margin={[12, 12]}
      containerPadding={[0, 0]}
      isDraggable={editing && !showNavPage}
      isResizable={editing && !showNavPage}
      onLayoutChange={handleLayoutChange}
    >
      {displayWidgets.map((widget) => {
        // Synthetic nav-page widget: render the nav page content directly
        if (widget.id === '__nav_page__') {
          return (
            <div key="__nav_page__" className="widget-card nav-page-widget">
              {navPageContent}
            </div>
          );
        }

        const theme = resolveTheme(widget.theme_id, themes);
        const style: Record<string, string> = {};
        if (theme?.background) style['--widget-bg' as string] = theme.background;
        if (theme?.border_color) style['--widget-border' as string] = `1px solid ${theme.border_color}`;
        if (theme?.border_radius) style['--widget-radius' as string] = theme.border_radius;
        if (theme?.text_color) style['--widget-text' as string] = theme.text_color;
        if (theme?.font_family) style['--widget-font' as string] = theme.font_family;
        if (theme?.padding) style['--widget-padding' as string] = theme.padding;
        if (theme?.shadow) style['--widget-shadow' as string] = theme.shadow;

        return (
          <div
            key={widget.id}
            className={`widget-card ${editing ? 'widget-editing' : ''}`}
            style={style}
            data-widget-type={widget.widget_type}
            data-tour={widget.widget_type === 'interests' ? 'interests' : widget.widget_type === 'posts' ? 'import' : undefined}
          >
            {editing && (
              <div className="widget-controls">
                {widget.widget_type === 'profile_header' && profile.is_own_profile && (
                  <button
                    className="widget-control-btn widget-control-config"
                    onClick={(e) => {
                      const rect = e.currentTarget.getBoundingClientRect();
                      window.dispatchEvent(new CustomEvent('profile:toggle-config', { detail: { widgetId: widget.id, btnRect: rect } }));
                    }}
                    title="Configure sections"
                    aria-label="Configure profile sections"
                  >
                    📝
                  </button>
                )}
                <button
                  className="widget-control-btn widget-control-delete"
                  onClick={() => onDeleteWidget?.(widget.id)}
                  title="Delete widget"
                  aria-label="Delete widget"
                >
                  ×
                </button>
              </div>
            )}

            {renderWidget(widget, profile, editing, {
              onViewProfile,
              onWidgetDataChange,
              editForm,
              onEditFormChange,
              navItems,
              activeNav,
              onNavSelect,
              onAddPage,
              onRemovePage,
            })}
          </div>
        );
      })}
    </GridLayout>
  );
}

export function renderWidget(
  widget: Widget,
  profile: ProfileData,
  editing: boolean,
  opts: {
    onViewProfile?: (username: string) => void;
    onWidgetDataChange?: (widgetId: string, data: Record<string, unknown>) => void;
    editForm?: Record<string, unknown>;
    onEditFormChange?: (form: Record<string, unknown>) => void;
    navItems?: NavItem[];
    activeNav?: string;
    onNavSelect?: (id: string) => void;
    onAddPage?: (name: string, type: string) => void;
    onRemovePage?: (id: string) => void;
  }
) {
  switch (widget.widget_type) {
    case 'profile_header':
      return <WidgetProfileHeader widget={widget} profile={profile} editing={editing} editForm={opts.editForm} onEditFormChange={opts.onEditFormChange} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'navigation':
      return (
        <WidgetNavigation
          navItems={opts.navItems || []}
          activeNav={opts.activeNav || 'profile'}
          onNavSelect={opts.onNavSelect || (() => {})}
          onAddPage={opts.onAddPage || (() => {})}
          onRemovePage={opts.onRemovePage || (() => {})}
          isOwnProfile={profile.is_own_profile}
        />
      );
    case 'friends':
      return <WidgetFriends username={profile.username} onViewProfile={opts.onViewProfile} />;
    case 'followers':
      return <WidgetFollowers username={profile.username} onViewProfile={opts.onViewProfile} />;
    case 'following':
      return <WidgetFollowing username={profile.username} onViewProfile={opts.onViewProfile} />;
    case 'music_player':
      return <WidgetMusicPlayer widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'photo_gallery':
      return <WidgetPhotoGallery widget={widget} username={profile.username} editing={editing} profile={profile} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'custom_links':
      return <WidgetCustomLinks widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'status':
      return <WidgetStatus widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'interests':
      return <WidgetInterests profile={profile} isOwnProfile={profile.is_own_profile} />;
    case 'stats':
      return <WidgetStats widget={widget} profile={profile} />;
    case 'wall':
      return <WidgetWall username={profile.username} isOwn={profile.is_own_profile} isFollowing={profile.is_following} visitorCount={profile.visitor_count} />;
    case 'posts':
      return <WidgetPosts username={profile.username} isOwnProfile={profile.is_own_profile} editing={editing} />;
    default:
      return <div style={{ color: 'var(--text-muted)' }}>Unknown widget: {widget.widget_type}</div>;
  }
}
