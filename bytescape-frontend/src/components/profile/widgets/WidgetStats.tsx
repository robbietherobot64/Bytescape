import type { ProfileData, Widget } from '../../../utils/api';

interface Props {
  widget: Widget;
  profile: ProfileData;
}

export default function WidgetStats({ widget, profile }: Props) {
  return (
    <div className="profile-stats">
      <span className="profile-stat"><strong>{profile.visitor_count}</strong> visitors</span>
    </div>
  );
}
