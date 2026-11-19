import type { ClassifiedCategory } from './api';

/** One shared taxonomy definition: cards, detail and composer all read
 *  these, so a label or a visibility rule can never drift between surfaces. */
export const CATEGORY_ICONS: Record<string, string> = {
  'for-sale': '🏷️',
  free: '🎁',
  housing: '🏠',
  jobs: '💼',
  gigs: '🎸',
  services: '🔧',
  community: '🤝',
  musicians: '🎵',
  iso: '🔎',
};

export const INTENT_LABELS: Record<'offer' | 'request', string> = {
  offer: 'OFFER',
  request: 'WANTED',
};

export function categoryIcon(rkey: string): string {
  return CATEGORY_ICONS[rkey] || '🏷️';
}

export function categoryLabel(categories: ClassifiedCategory[], rkey: string): string {
  return categories.find((c) => c.rkey === rkey)?.label || rkey;
}

export function intentLabel(intent: 'offer' | 'request'): string {
  return INTENT_LABELS[intent] || intent.toUpperCase();
}

/** Composer visibility rule. Housing/services requests are "looking for a
 *  room / help", not a priced offer; the server rejects a price on those. */
export function priceFieldApplies(
  category: ClassifiedCategory | undefined,
  intent: string,
): boolean {
  if (!category?.price_allowed) return false;
  if (intent === 'request' && (category.rkey === 'housing' || category.rkey === 'services')) {
    return false;
  }
  return true;
}
