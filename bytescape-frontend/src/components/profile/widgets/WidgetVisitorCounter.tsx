import type { ProfileData } from '../../../utils/api';

interface Props {
  profile: ProfileData;
}

// Old-school hit counter (spec §4.6): fixed-width odometer digits with leading
// zeros so the layout never jumps as the count grows. Read-only.
const ODOMETER_DIGITS = 6;

function formatCount(count: number): string {
  const clamped = Math.max(0, Math.floor(count));
  return String(clamped).padStart(ODOMETER_DIGITS, '0').slice(-ODOMETER_DIGITS);
}

export default function WidgetVisitorCounter({ profile }: Props) {
  const count = profile.visitor_count ?? 0;
  const digits = formatCount(count);

  return (
    <div className="visitor-counter-widget">
      <div className="visitor-counter-title">👁 Visitors</div>
      <div className="visitor-counter-odometer" aria-label={`${count} profile views`}>
        {digits.split('').map((digit, i) => (
          <span key={i} className="visitor-counter-digit">
            {digit}
          </span>
        ))}
      </div>
      <div className="visitor-counter-caption">times this page has been loaded</div>
    </div>
  );
}
