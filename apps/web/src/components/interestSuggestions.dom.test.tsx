// @vitest-environment jsdom
import { describe, expect, it, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import InterestSuggestions from './InterestSuggestions';
import AddCustomInterest from './AddCustomInterest';
import {
  INTEREST_CATEGORIES,
  INTEREST_SUGGESTIONS,
  MAX_INTERESTS,
  addCustomInterest,
  getInterestLabel,
  normalizeCustomInterest,
  toggleInterest,
} from '../utils/interests';

// Suggestion-population + custom-add flow tests (interest pickers pass,
// owner request 2026-11-25). Covers: (1) every INTEREST_SUGGESTIONS key is a
// real curated interest id with >= 5 suggestions (audit guard); (2) the
// suggestion panel renders for a selected suggestion-bearing interest,
// clicking a suggestion toggles it, and it hides without one; (3) the custom
// add flow normalizes, dedupes case-insensitively, respects the MAX cap, and
// reports via the aria live line; (4) shared helpers (getInterestLabel /
// addCustomInterest / toggleInterest) behave per contract.
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

const tick = () => new Promise<void>(r => setTimeout(r, 0));

async function click(el: Element) {
  await act(async () => {
    el.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true }));
    await tick();
    await tick();
  });
}

let container: HTMLDivElement;
let root: Root;

async function mount(element: ReactElement) {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(element);
    await tick();
    await tick();
  });
}

function setInput(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set;
  setter?.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

async function pressKey(input: HTMLInputElement, key: string) {
  await act(async () => {
    input.dispatchEvent(
      new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }),
    );
    await tick();
    await tick();
  });
}

// Derive a suggestion-bearing interest + its category from the live catalog so
// the DOM tests never hardcode ids that the audit may revise.
const allInterests = INTEREST_CATEGORIES.flatMap((c) => c.interests);
const hostInterest = allInterests.find((i) => (INTEREST_SUGGESTIONS[i.id]?.length ?? 0) > 0);
const hostCategory = hostInterest
  ? INTEREST_CATEGORIES.find((c) => c.interests.some((i) => i.id === hostInterest.id))
  : undefined;

afterEach(async () => {
  await act(async () => root?.unmount());
  container?.remove();
});

describe('INTEREST_SUGGESTIONS map (audit guard)', () => {
  it('every key is a real curated interest id with >= 5 suggestions', () => {
    const ids = new Set(allInterests.map((i) => i.id));
    for (const [key, list] of Object.entries(INTEREST_SUGGESTIONS)) {
      expect(ids.has(key), `key "${key}" must exist in INTEREST_CATEGORIES`).toBe(true);
      expect(list.length, `key "${key}" needs >= 5 suggestions`).toBeGreaterThanOrEqual(5);
      expect(new Set(list).size, `key "${key}" suggestions must be unique`).toBe(list.length);
    }
  });

  it('no suggestion collides with a curated interest id (case-insensitive)', () => {
    // A suggestion matching a curated id would double-store near-identical
    // interests ("Rust" vs "rust") because suggestion toggles are exact-match.
    const curatedIds = new Set(allInterests.map((i) => i.id.toLowerCase()));
    for (const [key, list] of Object.entries(INTEREST_SUGGESTIONS)) {
      for (const s of list) {
        expect(
          curatedIds.has(s.toLowerCase()),
          `key "${key}": suggestion "${s}" collides with a curated interest id`,
        ).toBe(false);
      }
    }
  });
});

describe('interests.ts helpers', () => {
  it('normalizeCustomInterest trims and collapses whitespace', () => {
    expect(normalizeCustomInterest('  My   Niche  ')).toBe('My Niche');
    expect(normalizeCustomInterest('   ')).toBe('');
  });

  it('addCustomInterest appends, dedupes case-insensitively, and no-ops at cap', () => {
    expect(addCustomInterest([], 'Sci-fi')).toEqual(['Sci-fi']);
    expect(addCustomInterest(['Sci-fi'], 'sci-FI')).toEqual(['Sci-fi']);
    expect(addCustomInterest(['Sci-fi'], '   ')).toEqual(['Sci-fi']);
    const full = Array.from({ length: MAX_INTERESTS }, (_, i) => `x${i}`);
    expect(addCustomInterest(full, 'fresh')).toEqual(full);
  });

  it('getInterestLabel renders emoji labels for curated ids and raw text otherwise', () => {
    if (hostInterest) {
      expect(getInterestLabel(hostInterest.id)).toBe(
        `${hostInterest.emoji} ${hostInterest.label}`,
      );
    }
    expect(getInterestLabel('Trilobite collecting')).toBe('Trilobite collecting');
  });

  it('toggleInterest adds, removes, and caps', () => {
    expect(toggleInterest([], 'a')).toEqual(['a']);
    expect(toggleInterest(['a'], 'a')).toEqual([]);
    const full = Array.from({ length: MAX_INTERESTS }, (_, i) => `x${i}`);
    expect(toggleInterest(full, 'fresh')).toEqual(full);
  });
});

describe('InterestSuggestions panel', () => {
  it('renders nothing when no suggestion-bearing interest is selected', async () => {
    if (!hostCategory) return;
    await mount(
      createElement(InterestSuggestions, {
        interests: [],
        categoryId: hostCategory.id,
        onToggle: () => {},
      }),
    );
    expect(container.querySelector('[role="group"]')).toBeNull();
  });

  it('renders >= 5 suggestion chips for a selected host and toggles on click', async () => {
    if (!hostInterest || !hostCategory) return;
    const toggled: string[] = [];
    await mount(
      createElement(InterestSuggestions, {
        interests: [hostInterest.id],
        categoryId: hostCategory.id,
        onToggle: (id: string) => toggled.push(id),
      }),
    );
    const group = container.querySelector<HTMLElement>('[role="group"]');
    expect(group).not.toBeNull();
    expect(group?.getAttribute('aria-label')).toBe('Suggested interests');
    expect(group?.textContent).toContain('More specific for');
    const chips = Array.from(group!.querySelectorAll('button.chip'));
    expect(chips.length).toBeGreaterThanOrEqual(5);
    const first = INTEREST_SUGGESTIONS[hostInterest.id][0];
    await click(chips[0]);
    expect(toggled).toEqual([first]);
  });

  it('marks an already-selected suggestion as pressed/selected', async () => {
    if (!hostInterest || !hostCategory) return;
    const picked = INTEREST_SUGGESTIONS[hostInterest.id][0];
    await mount(
      createElement(InterestSuggestions, {
        interests: [hostInterest.id, picked],
        categoryId: hostCategory.id,
        onToggle: () => {},
      }),
    );
    const pressed = container.querySelector('button.chip[aria-pressed="true"]');
    expect(pressed).not.toBeNull();
    expect(pressed?.classList.contains('selected')).toBe(true);
    expect(pressed?.textContent).toBe(picked);
  });
});

describe('AddCustomInterest flow', () => {
  it('opens the input from the toggle button and rejects blank input', async () => {
    const added: string[] = [];
    await mount(
      createElement(AddCustomInterest, { interests: [], onAdd: (t: string) => added.push(t) }),
    );
    const toggle = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === '+ Custom interest',
    );
    expect(toggle).toBeDefined();
    expect(toggle?.getAttribute('aria-expanded')).toBe('false');
    await click(toggle!);
    const input = container.querySelector<HTMLInputElement>('input[aria-label="Custom interest"]');
    expect(input).not.toBeNull();
    setInput(input!, '   ');
    await pressKey(input!, 'Enter');
    expect(added).toEqual([]);
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('Type an interest');
  });

  it('rejects a case-insensitive duplicate', async () => {
    const added: string[] = [];
    await mount(
      createElement(AddCustomInterest, {
        interests: ['Sci-fi'],
        onAdd: (t: string) => added.push(t),
      }),
    );
    await click(
      Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === '+ Custom interest',
      )!,
    );
    const input = container.querySelector<HTMLInputElement>('input[aria-label="Custom interest"]');
    setInput(input!, 'sci-FI');
    await pressKey(input!, 'Enter');
    expect(added).toEqual([]);
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('Already selected');
  });

  it('rejects adds at the MAX_INTERESTS cap', async () => {
    const added: string[] = [];
    const full = Array.from({ length: MAX_INTERESTS }, (_, i) => `x${i}`);
    await mount(
      createElement(AddCustomInterest, { interests: full, onAdd: (t: string) => added.push(t) }),
    );
    await click(
      Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === '+ Custom interest',
      )!,
    );
    const input = container.querySelector<HTMLInputElement>('input[aria-label="Custom interest"]');
    setInput(input!, 'one more');
    await pressKey(input!, 'Enter');
    expect(added).toEqual([]);
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('Maximum reached');
  });

  it('adds a normalized custom interest and confirms via the status line', async () => {
    const added: string[] = [];
    await mount(
      createElement(AddCustomInterest, { interests: [], onAdd: (t: string) => added.push(t) }),
    );
    await click(
      Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === '+ Custom interest',
      )!,
    );
    const input = container.querySelector<HTMLInputElement>('input[aria-label="Custom interest"]');
    setInput(input!, '  My   Niche  ');
    await pressKey(input!, 'Enter');
    expect(added).toEqual(['My Niche']);
    expect(container.querySelector('[role="status"]')?.textContent).toBe('Added "My Niche"');
    expect(input!.value).toBe('');
  });

  it('closes on Escape', async () => {
    await mount(createElement(AddCustomInterest, { interests: [], onAdd: () => {} }));
    await click(
      Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === '+ Custom interest',
      )!,
    );
    const input = container.querySelector<HTMLInputElement>('input[aria-label="Custom interest"]');
    await pressKey(input!, 'Escape');
    expect(container.querySelector('input[aria-label="Custom interest"]')).toBeNull();
  });
});
