import type { ProfileData, Widget, WidgetTheme } from '../../utils/api';
import WidgetBanner from './widgets/WidgetBanner';
import WidgetAvatarName from './widgets/WidgetAvatarName';
import WidgetAbout from './widgets/WidgetAbout';
import WidgetStats from './widgets/WidgetStats';
import WidgetPosts from './widgets/WidgetPosts';
import WidgetFriends from './widgets/WidgetFriends';
import WidgetFollowing from './widgets/WidgetFollowing';
import WidgetWall from './widgets/WidgetWall';
import WidgetMusicPlayer from './widgets/WidgetMusicPlayer';
import WidgetPhotoGallery from './widgets/WidgetPhotoGallery';
import WidgetCustomLinks from './widgets/WidgetCustomLinks';
import WidgetStatus from './widgets/WidgetStatus';

interface Props {
  widgets: Widget[];
  themes: WidgetTheme[];
  profile: ProfileData;
  editing: boolean;
  onViewProfile?: (username: string) => void;
  onDeleteWidget?: (id: string) => void;
  onOpenThemeEditor?: (widgetId: string) => void;
  onMoveWidget?: (id: string, direction: 'up' | 'down') => void;
  onWidgetDataChange?: (widgetId: string, data: Record<string, unknown>) => void;
  editForm?: Record<string, unknown>;
  onEditFormChange?: (form: Record<string, unknown>) => void;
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
  onMoveWidget,
  onWidgetDataChange,
  editForm,
  onEditFormChange,
}: Props) {
  return (
    <div className="profile-grid">
      {widgets.map((widget, idx) => {
        const theme = resolveTheme(widget.theme_id, themes);
        const style: Record<string, string> = {
          gridColumn: `span ${widget.col_span}`,
        };
        if (theme?.background) style['--widget-bg' as string] = theme.background;
        if (theme?.border_color) style['--widget-border' as string] = `1px solid ${theme.border_color}`;
        if (theme?.border_radius) style['--widget-radius' as string] = theme.border_radius;
        if (theme?.text_color) style['--widget-text' as string] = theme.text_color;
        if (theme?.font_family) style['--widget-font' as string] = theme.font_family;
        if (theme?.padding) style['--widget-padding' as string] = theme.padding;
        if (theme?.shadow) style['--widget-shadow' as string] = theme.shadow;

        const canMoveUp = idx > 0;
        const canMoveDown = idx < widgets.length - 1;

        return (
          <div
            key={widget.id}
            className={`widget-card ${editing ? 'widget-editing' : ''}`}
            style={style}
          >
            {editing && (
              <div className="widget-controls">
                <button
                  className="widget-control-btn"
                  onClick={() => onMoveWidget?.(widget.id, 'up')}
                  disabled={!canMoveUp}
                  title="Move up"
                >
                  ▲
                </button>
                <button
                  className="widget-control-btn"
                  onClick={() => onMoveWidget?.(widget.id, 'down')}
                  disabled={!canMoveDown}
                  title="Move down"
                >
                  ▼
                </button>
                <button
                  className="widget-control-btn"
                  onClick={() => onOpenThemeEditor?.(widget.id)}
                  title="Theme settings"
                >
                  ⚙
                </button>
                <button
                  className="widget-control-btn widget-control-delete"
                  onClick={() => onDeleteWidget?.(widget.id)}
                  title="Delete widget"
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
            })}
          </div>
        );
      })}
    </div>
  );
}

function renderWidget(
  widget: Widget,
  profile: ProfileData,
  editing: boolean,
  opts: {
    onViewProfile?: (username: string) => void;
    onWidgetDataChange?: (widgetId: string, data: Record<string, unknown>) => void;
    editForm?: Record<string, unknown>;
    onEditFormChange?: (form: Record<string, unknown>) => void;
  }
) {
  switch (widget.widget_type) {
    case 'banner':
      return <WidgetBanner widget={widget} profile={profile} editing={editing} editForm={opts.editForm} onEditFormChange={opts.onEditFormChange} />;
    case 'avatar_name':
      return <WidgetAvatarName widget={widget} profile={profile} editing={editing} editForm={opts.editForm} onEditFormChange={opts.onEditFormChange} />;
    case 'about':
      return <WidgetAbout widget={widget} profile={profile} editing={editing} editForm={opts.editForm} onEditFormChange={opts.onEditFormChange} />;
    case 'stats':
      return <WidgetStats widget={widget} profile={profile} />;
    case 'posts':
      return <WidgetPosts username={profile.username} />;
    case 'friends':
      return <WidgetFriends username={profile.username} onViewProfile={opts.onViewProfile} />;
    case 'following':
      return <WidgetFollowing username={profile.username} onViewProfile={opts.onViewProfile} />;
    case 'wall':
      return <WidgetWall username={profile.username} isOwn={profile.is_own_profile} isFollowing={profile.is_following} />;
    case 'music_player':
      return <WidgetMusicPlayer widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'photo_gallery':
      return <WidgetPhotoGallery widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'custom_links':
      return <WidgetCustomLinks widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    case 'status':
      return <WidgetStatus widget={widget} editing={editing} onDataChange={(data) => opts.onWidgetDataChange?.(widget.id, data)} />;
    default:
      return <div style={{ color: 'var(--text-muted)' }}>Unknown widget: {widget.widget_type}</div>;
  }
}
