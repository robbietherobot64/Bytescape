import { useEffect, useState } from 'react';

/**
 * Terminal-style loading scroll shown while the personalized feed is being
 * computed. Instead of leaking unpersonalized posts, we animate a monospaced
 * log naming the REAL stages of the in-flight request — saved interests, the
 * seed/page fetch against /api/feed/combined, dedup + rank — so there is
 * never a silent "random posts" window and the copy is never generic jargon
 * (owner issue #92 round 2).
 *
 * End state (owner QA 2026-11-17): if the reveal animation outlasts the data,
 * the log HOLDS on a "loading…" line with a blinking block cursor. It must
 * never finish on a readiness claim the data hasn't earned, and never go
 * blank/dead-air while the fetch is still in flight.
 */
export default function TerminalLoader({
  sources,
  phase = 'seed',
}: {
  sources: string[];
  /** 'seed' = initial feed fetch; 'page' = load-more cursor page fetch. */
  phase?: 'seed' | 'page';
}) {
  const lines = buildLines(sources, phase);
  const [visible, setVisible] = useState(1);

  useEffect(() => {
    setVisible(1);
    const id = setInterval(() => {
      setVisible(v => (v >= lines.length ? lines.length : v + 1));
    }, 260);
    return () => clearInterval(id);
  }, [lines.length]);

  // Reveal finished but data hasn't unmounted us yet → hold the tail line.
  const finished = visible >= lines.length;

  return (
    <div className="terminal-loader" aria-busy="true" aria-live="polite">
      <div className="terminal-loader-inner">
        {lines.slice(0, visible).map((l, i) => (
          <div key={i} className={l.kind === 'sys' ? 'tl-sys' : 'tl-item'}>
            <span className="tl-glyph">{l.kind === 'sys' ? '›' : '+'}</span>{' '}
            {l.text}
          </div>
        ))}
        <div className="tl-cursor">
          {finished ? (
            <>loading… <span className="tl-blink">█</span></>
          ) : (
            <><span className="tl-glyph">›</span> <span className="tl-blink">█</span></>
          )}
        </div>
      </div>
    </div>
  );
}

type Line = { text: string; kind: 'sys' | 'item' };

export function buildLines(sources: string[], phase: 'seed' | 'page'): Line[] {
  const src = sources.filter(Boolean).slice(0, 6);
  const lines: Line[] = [];

  if (phase === 'seed') {
    // The initial load's real pipeline, in flight order: interests are read
    // from /api/profile/me first, then the seed fetch runs against
    // /api/feed/combined?phase=seed, and the response is deduped + ranked
    // into the visible feed.
    lines.push({ text: 'bytescape feed :: assembling personalized stream', kind: 'sys' });
    if (src.length > 0) {
      lines.push({ text: 'GET /api/profile/me :: saved interests', kind: 'item' });
      src.forEach(s => lines.push({ text: `interest: ${s}`, kind: 'item' }));
    }
    lines.push({ text: 'GET /api/feed/combined?phase=seed', kind: 'sys' });
    lines.push({ text: 'fetching from followed networks + interest sources', kind: 'sys' });
    lines.push({ text: 'deduplicating into ranked feed', kind: 'sys' });
  } else {
    // Load-more: a keyset-cursor page fetch against the same endpoint,
    // then the fetched page is deduped into the visible feed.
    lines.push({ text: 'bytescape feed :: fetching next page', kind: 'sys' });
    if (src.length > 0) {
      src.forEach(s => lines.push({ text: `interest: ${s}`, kind: 'item' }));
    }
    lines.push({ text: 'GET /api/feed/combined?cursor=next-page', kind: 'sys' });
    lines.push({ text: 'deduplicating page into feed', kind: 'sys' });
  }
  return lines;
}
