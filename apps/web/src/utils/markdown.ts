/**
 * Minimal, SAFE markdown handling for fediverse (Lemmy/PieFed) post bodies.
 *
 * Fediverse posts arrive with raw markdown (links, emphasis, headings, code)
 * that currently renders as literal text. This module parses a small, safe
 * subset into segments that the React component renders as elements — React
 * escapes all text, so no raw HTML can execute. Source HTML is stripped up
 * front (tags + script bodies), and link URLs are scheme-sanitized (only
 * http/https/mailto survive), so crafted markdown cannot inject script.
 *
 * Scope (owner spec): links, bold, italic, headings, inline code, bare URLs.
 * Everything else renders as escaped plain text.
 */

export type Seg =
  | { t: 'text'; v: string }
  | { t: 'link'; text: string; href: string }
  | { t: 'strong'; v: string }
  | { t: 'em'; v: string }
  | { t: 'code'; v: string }
  | { t: 'heading'; level: number; v: string }
  | { t: 'hashtag'; label: string };

// Entity names mirror bytescape-server html_to_text (import_mastodon.rs).
const NAMED_ENTITIES: ReadonlyArray<[string, string]> = [
  ['&nbsp;', ' '],
  ['&lt;', '<'],
  ['&gt;', '>'],
  ['&quot;', '"'],
  ['&#39;', "'"],
  ['&apos;', "'"],
  ['&rsquo;', '\u2019'],
  ['&lsquo;', '\u2018'],
  ['&hellip;', '\u2026'],
  ['&mdash;', '\u{2014}'],
];

function decodeEntities(s: string): string {
  let out = s;
  // Named entities first; `&amp;` is resolved LAST so inputs like
  // `&amp;lt;` are not double-decoded (same ordering as html_to_text).
  for (const [ent, ch] of NAMED_ENTITIES) out = out.split(ent).join(ch);
  out = out.replace(/&#x([0-9a-fA-F]{1,6});/gi, (m, hex: string) => {
    const cp = parseInt(hex, 16);
    // Reject NUL, out-of-range, and surrogate code points (String.fromCodePoint throws on the latter two; NUL would be a control-char surprise in text).
    if (!Number.isFinite(cp) || cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return m;
    return String.fromCodePoint(cp);
  });
  out = out.replace(/&#(\d{1,6});/g, (m, dec: string) => {
    const cp = parseInt(dec, 10);
    if (!Number.isFinite(cp) || cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return m;
    return String.fromCodePoint(cp);
  });
  return out.split('&amp;').join('&');
}

/** Remove raw HTML: script/style bodies first, then any tag, then decode entities. */
export function stripHtml(input: string): string {
  const stripped = input
    .replace(/<script\b[^<]*(?:(?!<\/script>)<[^<]*)*<\/script>/gi, '')
    .replace(/<style\b[^<]*(?:(?!<\/style>)<[^<]*)*<\/style>/gi, '')
    .replace(/<[^>]*>/g, '');
  // Decoded text is still rendered as React children (auto-escaped), so
  // an entity that resolves to `<...>` can never execute.
  return decodeEntities(stripped);
}

/** Reject strings containing whitespace or control characters (smuggling). */
function hasControlOrSpace(u: string): boolean {
  for (const ch of u) {
    const c = ch.codePointAt(0)!;
    if (c <= 0x20 || c === 0x7f) return true;
  }
  return false;
}

/** Allow only http/https/mailto URLs; anything else (javascript:, data:, ...) is rejected. */
export function sanitizeUrl(raw: string): string | null {
  const u = raw.trim();
  if (hasControlOrSpace(u)) return null;
  if (/^(https?:\/\/|mailto:)/i.test(u)) return u;
  return null;
}

/** Unescape markdown backslash escapes (e.g. backslash-hash to hash). */
function unescapeMd(s: string): string {
  return s.replace(/\\([\\`*_{}[\]()#+\-.!>])/g, '$1');
}

// Inline token order matters: code -> link -> bold -> italic -> bare URL ->
// hashtag. The hashtag alternative carries a prefix group so `C#` stays text
// (a `#` must sit at string start or after whitespace, so URLs with `#`
// fragments and words like `C#` are never tokenized as hashtags). Split
// headings need `# ` + space, so `#tag` is never eaten as a heading either.
const INLINE_RE =
  /(`[^`\n]+`)|(\[[^\]\n]*\]\([^()\n]*(?:\([^()\n]*\)[^()\n]*)*\))|(\*\*[^*\n]+\*\*)|(\*[^*\n]+\*)|(_[^_\n]+_)|(https?:\/\/[^\s<>"')\]]+)|(^|\s)(#[\p{L}\p{N}_]+)/gu;

/**
 * Parse a body string into render segments. Deterministic and pure — the
 * escaping guarantee comes from rendering text as React children (never
 * `dangerouslySetInnerHTML`), plus `stripHtml`/`sanitizeUrl` here.
 */
export function parseMarkdown(src: string): Seg[] {
  const clean = stripHtml(src);
  const segs: Seg[] = [];
  let pos = 0;
  let match: RegExpExecArray | null;
  INLINE_RE.lastIndex = 0;
  while ((match = INLINE_RE.exec(clean)) !== null) {
    if (match.index > pos) {
      segs.push(...splitHeading(clean.slice(pos, match.index)));
    }
    const [full, code, link, strong, emStar, emUnder, bareUrl, tagPrefix, hashtag] = match;
    const em = emStar ?? emUnder;
    if (code) {
      segs.push({ t: 'code', v: code.slice(1, -1) });
    } else if (link) {
      const m = link.match(/^\[([^\]]*)\]\(([^()]*(?:\([^()]*\)[^()]*)*)\)$/);
      if (m) {
        const text = unescapeMd(m[1]);
        const href = sanitizeUrl(m[2]);
        if (href) segs.push({ t: 'link', text, href });
        else segs.push({ t: 'text', v: text });
      } else {
        segs.push({ t: 'text', v: link });
      }
    } else if (strong) {
      segs.push({ t: 'strong', v: unescapeMd(strong.slice(2, -2)) });
    } else if (em) {
      segs.push({ t: 'em', v: unescapeMd(em.slice(1, -1)) });
    } else if (bareUrl) {
      const href = sanitizeUrl(bareUrl);
      if (href) segs.push({ t: 'link', text: bareUrl, href });
      else segs.push({ t: 'text', v: bareUrl });
    } else if (hashtag) {
      // Keep the whitespace/line-start prefix as plain text before the tag.
      if (tagPrefix) segs.push({ t: 'text', v: tagPrefix });
      segs.push({ t: 'hashtag', label: hashtag.slice(1) });
    }
    pos = match.index + full.length;
  }
  if (pos < clean.length) {
    segs.push(...splitHeading(clean.slice(pos)));
  }
  return mergeText(segs);
}

/** Detect heading prefixes (#, ##, ###) at the start of a line. */
function splitHeading(s: string): Seg[] {
  const out: Seg[] = [];
  const lines = s.split('\n');
  lines.forEach((line, i) => {
    const m = line.match(/^(#{1,3})\s+(.*)$/);
    if (m) {
      out.push({ t: 'heading', level: m[1].length, v: unescapeMd(m[2]) });
    } else {
      out.push({ t: 'text', v: unescapeMd(line) });
    }
    if (i < lines.length - 1) out.push({ t: 'text', v: '\n' });
  });
  return out;
}

/** Collapse adjacent text segments for simpler output. */
function mergeText(segs: Seg[]): Seg[] {
  const out: Seg[] = [];
  for (const s of segs) {
    const last = out[out.length - 1];
    if (s.t === 'text' && last && last.t === 'text') {
      last.v += s.v;
    } else {
      out.push(s);
    }
  }
  return out;
}
