import React from 'react';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { render, waitFor } from '@testing-library/react';
import { VaultFileModal } from './VaultFileModal';
import type { VaultFile } from '../types';

const invokeMock = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock('./VideoPlayer', () => ({
  VideoPlayer: ({ src, className }: { src: string; className?: string }) =>
    React.createElement('div', {
      'data-testid': 'video-player',
      'data-src': src,
      className,
    }),
}));

function makeFile(overrides: Partial<VaultFile> = {}): VaultFile {
  return {
    id: 'file-1',
    name: 'photo.png',
    mime_type: 'image/png',
    kind: 'Image',
    size: 1024,
    blob_hash: 'hash-1',
    thumbnail_hash: null,
    source: 'Local',
    item_id: null,
    added_at: Date.now(),
    created_at: Date.now(),
    tags: [],
    ...overrides,
  };
}

function buildProps(selectedFile: VaultFile, overrides: Partial<React.ComponentProps<typeof VaultFileModal>> = {}) {
  return {
    selectedFile,
    selectedIndex: 0,
    filteredFilesLength: 1,
    canNavigateModal: false,
    onClose: () => {},
    onPrevious: () => {},
    onNext: () => {},
    onDelete: () => {},
    KIND_EMOJI: {},
    sourceEmoji: () => 'box',
    formatFileSize: () => '1 KB',
    formatTimeFull: () => 'now',
    ...overrides,
  } satisfies React.ComponentProps<typeof VaultFileModal>;
}

describe('VaultFileModal', () => {
  const createObjectURL = vi.fn();
  const revokeObjectURL = vi.fn();

  beforeEach(() => {
    invokeMock.mockReset();
    createObjectURL.mockReset();
    revokeObjectURL.mockReset();

    createObjectURL
      .mockReturnValueOnce('blob:preview-1')
      .mockReturnValueOnce('blob:preview-2')
      .mockReturnValue('blob:preview-fallback');

    Object.defineProperty(URL, 'createObjectURL', {
      writable: true,
      value: createObjectURL,
    });
    Object.defineProperty(URL, 'revokeObjectURL', {
      writable: true,
      value: revokeObjectURL,
    });
  });

  afterEach(() => {
    vi.clearAllMocks();
  });

  it('revokes the previous preview URL when the selected file changes', async () => {
    invokeMock
      .mockResolvedValueOnce([1, 2, 3])
      .mockResolvedValueOnce([4, 5, 6]);

    const firstFile = makeFile({ id: 'file-1', name: 'first.png' });
    const secondFile = makeFile({ id: 'file-2', name: 'second.png' });

    const view = render(React.createElement(VaultFileModal, buildProps(firstFile, {
      filteredFilesLength: 2,
    })));

    await waitFor(() => {
      expect(createObjectURL).toHaveBeenCalledTimes(1);
    });

    view.rerender(React.createElement(VaultFileModal, buildProps(secondFile, {
      selectedIndex: 1,
      filteredFilesLength: 2,
    })));

    await waitFor(() => {
      expect(createObjectURL).toHaveBeenCalledTimes(2);
      expect(revokeObjectURL).toHaveBeenCalledWith('blob:preview-1');
    });
  });

  it('revokes the active preview URL on unmount', async () => {
    invokeMock.mockResolvedValueOnce([1, 2, 3]);

    const view = render(React.createElement(VaultFileModal, buildProps(makeFile())));

    await waitFor(() => {
      expect(createObjectURL).toHaveBeenCalledTimes(1);
    });

    view.unmount();

    expect(revokeObjectURL).toHaveBeenCalledWith('blob:preview-1');
  });
});
