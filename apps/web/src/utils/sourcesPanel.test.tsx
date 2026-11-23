import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
// Deep source import — the package barrel pulls EventsLayout → map-ui →
// leaflet, which touches `window` at module load and this suite runs in the
// node environment (same constraint as suggestedGroups.test.ts). The panel
// module itself is browser-free.
import SourcesPanel from '../../../../packages/events-ui/src/SourcesPanel';
import type { SourceCategory, SuggestedCommunityItem } from '../../../../packages/events-ui/src/sourceTypes';

// Regression (owner 2026-11-19): the right-hand Groups panel became a fully
// expanded "Suggested for you" wall listing a row per interest match. The
// panel must render COMPACT/COLLAPSED as before — every section collapsed by
// default with an informative count — with the interest-driven community
// suggestions living inside the single panel's Groups section, ranked and
// one-click followable. Rendered markup is asserted with renderToStaticMarkup
// (node env, same convention as the other web suites — no DOM needed).

const CATEGORIES: SourceCategory[] = [
  {
    id: 'groups',
    label: 'Groups',
    icon: '👥',
    items: [
      { id: 'sub-1', label: 'Followed Cats', source_id: 'https://lemmy.world/c/cats', source_type: 'community' },
    ],
  },
];

const SUGGESTED: SuggestedCommunityItem[] = [
  {
    id: 'https://sh.itjust.works/c/cats',
    label: 'cats',
    sublabel: '@sh.itjust.works · 7.3k',
    tooltip: 'Cats — c/cats@sh.itjust.works · 7.3k subscribers',
  },
  {
    id: 'https://lemmy.world/c/dogs',
    label: 'dogs',
    sublabel: '@lemmy.world · 7.7k',
    tooltip: 'Dogs — c/dogs@lemmy.world · 7.7k subscribers',
  },
];

const NOOP = () => {};

function renderPanel(props: {
  suggested?: SuggestedCommunityItem[];
  initialOpenSections?: Record<string, boolean>;
}) {
  return renderToStaticMarkup(
    createElement(SourcesPanel, {
      categories: CATEGORIES,
      onScope: NOOP,
      onDelete: NOOP,
      suggested: props.suggested,
      onFollowSuggested: NOOP,
      onOpenSuggested: NOOP,
      initialOpenSections: props.initialOpenSections,
    }),
  );
}

describe('SourcesPanel — groups suggestions presentation', () => {
  it('renders every section collapsed by default — never a fully expanded list', () => {
    const html = renderPanel({ suggested: SUGGESTED });
    // Collapsed sections: the counts are in the headers…
    expect(html).toContain('Groups (3)');
    // …and no rows are mounted at all.
    expect(html).not.toContain('sources-item');
    expect(html).not.toContain('+ Follow');
    expect(html).not.toContain('sources-item-label');
  });

  it('keeps suggestions inside the single panel — no standalone "Suggested for you" block', () => {
    const html = renderPanel({ suggested: SUGGESTED, initialOpenSections: { groups: true } });
    expect(html).not.toContain('Suggested for you');
    // The suggestions are rows of the panel's Groups section.
    const panelStart = html.indexOf('sources-panel');
    const catsRow = html.indexOf('cats');
    const followBtn = html.indexOf('+ Follow');
    expect(panelStart).toBeGreaterThanOrEqual(0);
    expect(catsRow).toBeGreaterThan(panelStart);
    expect(followBtn).toBeGreaterThan(panelStart);
  });

  it('renders suggestions ranked and one-click followable when the section is opened', () => {
    const html = renderPanel({ suggested: SUGGESTED, initialOpenSections: { groups: true } });
    // Ranked order preserved: cats before dogs.
    expect(html.indexOf('cats')).toBeLessThan(html.indexOf('dogs'));
    // One-click follow button per suggestion.
    expect(html.match(/\+ Follow/g)?.length).toBe(2);
    // Followed groups keep their remove affordance; suggestions never do.
    expect(html).toContain('chip-x');
  });

  it('counts suggestions in the Groups header so a collapsed section stays informative', () => {
    expect(renderPanel({})).toContain('Groups (1)');
    expect(renderPanel({ suggested: SUGGESTED })).toContain('Groups (3)');
  });
});
