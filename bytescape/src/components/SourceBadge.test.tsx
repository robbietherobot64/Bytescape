import { render, screen } from '@testing-library/react';
import { SourceBadge } from './SourceBadge';

describe('SourceBadge', () => {
  it('renders bluesky source with emoji', () => {
    render(<SourceBadge source="bluesky" />);
    expect(screen.queryByText('🦋 Bluesky')).not.toBeNull();
  });

  it('renders activitypub source with emoji', () => {
    render(<SourceBadge source="activitypub" />);
    expect(screen.queryByText('🌐 Fediverse')).not.toBeNull();
  });

  it('renders bytescape source with emoji', () => {
    render(<SourceBadge source="bytescape" />);
    expect(screen.queryByText('✨ Bytescape')).not.toBeNull();
  });

  it('renders archive source with emoji', () => {
    render(<SourceBadge source="archive" />);
    expect(screen.queryByText('📦 Archive')).not.toBeNull();
  });

  it('maps legacy mastodon to activitypub', () => {
    render(<SourceBadge source="mastodon" />);
    expect(screen.queryByText('🌐 Fediverse')).not.toBeNull();
  });

  it('maps legacy facebook to archive', () => {
    render(<SourceBadge source="facebook" />);
    expect(screen.queryByText('📦 Archive')).not.toBeNull();
  });

  it('falls back for unknown source', () => {
    render(<SourceBadge source="custom" />);
    expect(screen.queryByText('📝 custom')).not.toBeNull();
  });
});
