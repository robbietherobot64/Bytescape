import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { FeedScreen } from './FeedScreen';

const querySelectorAllSpy = vi.spyOn(document, 'querySelectorAll');
const useUnifiedFeedMock = vi.hoisted(() => vi.fn());

const makeUnifiedFeedState = (overrides: Record<string, unknown> = {}) => ({
  feedEntries: [],
  isLoading: false,
  feedError: null,
  cursor: null,
  isFetchingMore: false,
  followingList: [],
  savedFeeds: [],
  followedHashtags: [],
  setFollowedHashtags: vi.fn(),
  vaultSources: [],
  archiveTotal: 0,
  fetchFeed: vi.fn(),
  handleLoadMore: vi.fn(),
  ...overrides,
});

vi.mock('@tauri-apps/api/path', () => ({
  appDataDir: vi.fn().mockResolvedValue('/tmp'),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  convertFileSrc: (value: string) => value,
}));

vi.mock('../components/ComposeBox', () => ({
  ComposeBox: () => React.createElement('div', { 'data-testid': 'compose-box' }),
}));

vi.mock('../components/FeedRightPanel', () => ({
  FeedRightPanel: () => React.createElement('div', { 'data-testid': 'feed-right-panel' }),
}));

vi.mock('../components/FriendsPanel', () => ({
  FriendsPanel: () => React.createElement('div', { 'data-testid': 'friends-panel' }),
}));

vi.mock('../components/feed/VirtualizedFeedList', () => ({
  VirtualizedFeedList: ({ entries }: { entries: unknown[] }) =>
    React.createElement('div', { 'data-testid': 'virtualized-feed-list' }, String(entries.length)),
}));

vi.mock('../hooks/useUnifiedFeed', () => ({
  FEED_FILTER_ALL: '__all__',
  FEED_TAB_LABELS: {
    all: 'All',
    following: 'Following',
    subscribed: 'Subscribed',
    groups: 'Groups',
    forums: 'Forums',
    rss: 'RSS',
  },
  useUnifiedFeed: useUnifiedFeedMock,
}));

describe('FeedScreen media lens switching', () => {
  beforeEach(() => {
    querySelectorAllSpy.mockClear();
    useUnifiedFeedMock.mockReturnValue(makeUnifiedFeedState());
  });

  it('does not run a global video element teardown on lens toggle', () => {
    render(
      React.createElement(FeedScreen, {
        auth: null,
        activeTab: 'all',
        setActiveTab: vi.fn(),
      }),
    );

    fireEvent.change(screen.getByDisplayValue('⊞ All Media'), { target: { value: 'video' } });

    expect(querySelectorAllSpy).not.toHaveBeenCalledWith('video');
  });

  it('keeps backend-classified video entries visible in video lens', () => {
    useUnifiedFeedMock.mockReturnValue(
      makeUnifiedFeedState({
        feedEntries: [
          {
            id: 'video-item-type',
            content: 'Video detected from item_type',
            media_urls: ['blob:video-a'],
            media_kinds: ['unknown'],
            media_mimes: [],
            item_type: 'Video',
          },
          {
            id: 'video-mime',
            content: 'Video detected from MIME type',
            media_urls: ['blob:video-b'],
            media_kinds: ['unknown'],
            media_mimes: ['video/mp4'],
            item_type: 'Status',
          },
          {
            id: 'image-only',
            content: 'Image entry',
            media_urls: ['https://example.com/image.jpg'],
            media_kinds: ['image'],
            media_mimes: ['image/jpeg'],
            item_type: 'Status',
          },
        ],
      }),
    );

    render(
      React.createElement(FeedScreen, {
        auth: null,
        activeTab: 'all',
        setActiveTab: vi.fn(),
      }),
    );

    fireEvent.change(screen.getByDisplayValue('⊞ All Media'), { target: { value: 'video' } });

    expect(screen.getByTestId('virtualized-feed-list').textContent).toBe('2');
  });
});
