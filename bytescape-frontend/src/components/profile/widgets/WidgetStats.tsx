import type { ProfileData, Widget } from '../../../utils/api';

interface Props {
  widget: Widget;
  profile: ProfileData;
}

/** Minimal visitor counter badge — not a centerpiece widget. */
export default function WidgetStats({ widget, profile }: Props) {
  const count = profile.visitor_count ?? 0;
  return (
    <div className="visitor-badge">
      <span className="visitor-badge-count">{String(count).padStart(6, '0')}</span>
      <span className="visitor-badge-label">visitors</span>
    </div>
  );
}
