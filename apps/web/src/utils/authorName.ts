/**
 * Dedupe rule for two-slot author headers (display name + handle).
 *
 * Threadiverse (Lemmy/PieFed) posts carry no server-side display name, so the
 * name slot fell back to the handle and rendered it twice. Mastodon/Bluesky
 * authors with real display names must be unaffected.
 *
 * Returns the display name to render in the name slot, or `null` when the slot
 * must be suppressed: absent/empty, or equal to the handle after ignoring a
 * single leading `@` on either side (exact match only — no fuzzy matching).
 */
export function authorNameSlot(
  display: string | null | undefined,
  handle: string | null | undefined,
): string | null {
  const name = display?.trim();
  if (!name) return null;
  return name.replace(/^@/, '') === (handle ?? '').replace(/^@/, '') ? null : name;
}
