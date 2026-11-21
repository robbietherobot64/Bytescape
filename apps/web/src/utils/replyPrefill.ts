// Reply-in-comments UX (owner): hitting reply prefills the composer with an
// @mention of the parent comment's author ("@theirhandle ") instead of showing
// the old "Replying to a comment" chip.
//
// Returns the new composer text, or null when the composer must be left
// untouched:
//   - not a fresh open (a reply target is already active),
//   - the composer already holds text (never clobber what the user typed),
//   - the author handle is missing/blank (never fabricate one).
export function replyPrefillText(
  handle: string | null | undefined,
  currentText: string,
  freshOpen: boolean,
): string | null {
  if (!freshOpen || currentText !== '') return null;
  const mention = (handle ?? '').trim();
  if (!mention) return null;
  return `${mention.startsWith('@') ? mention : `@${mention}`} `;
}
