/**
 * Pixel-art brand components — "old web, done right".
 * Data lives in pixelart.generated.ts (produced by scripts/brandkit.py):
 * the PS2P-derived wordmark + "b" mark grid, and XP-beveled colored module
 * icons. All rect lists are precomputed at module scope so re-renders
 * (sidebar badge ticks etc.) allocate nothing.
 */
import React from 'react';
import { WORDMARK, MARK_B, MODULE_ICONS, MODULE_ICONS_FULL } from './pixelart.generated';

type Run = readonly [number, number, number]; // x, y, w
type ColorRun = readonly [number, number, number, string]; // x, y, w, color

function runRects(runs: ReadonlyArray<Run>, fill: string, cell: number): React.ReactNode[] {
  return runs.map(([x, y, w]) => (
    <rect key={`${x},${y}`} x={x * cell} y={y * cell} width={w * cell} height={cell} fill={fill} />
  ));
}

function colorRunRects(runs: ReadonlyArray<ColorRun>, cell: number): React.ReactNode[] {
  return runs.map(([x, y, w, color]) => (
    <rect key={`${x},${y}`} x={x * cell} y={y * cell} width={w * cell} height={cell} fill={color} />
  ));
}

/* ── Mark: Luna-tile "b" app icon (colored) or mono b glyph ──────────── */
const MONO_MARK_RECTS = runRects(MARK_B.runs, 'currentColor', 1);

export function BrandMark({
  size = 16,
  mono = false,
  className,
}: {
  size?: number;
  mono?: boolean;
  className?: string;
}) {
  if (mono) {
    return (
      <svg
        className={className ? `brand-mark ${className}` : 'brand-mark'}
        width={size}
        height={(MARK_B.height * size) / MARK_B.width}
        viewBox={`0 0 ${MARK_B.width} ${MARK_B.height}`}
        shapeRendering="crispEdges"
        role="img"
        aria-label="Bytescape"
      >
        {MONO_MARK_RECTS}
      </svg>
    );
  }
  return (
    <img
      className={className ? `brand-mark ${className}` : 'brand-mark'}
      src="/brand/logo-mark.svg"
      width={size}
      height={size}
      alt="Bytescape"
    />
  );
}

/* ── Wordmark: PS2P "bytescape" + trailing block cursor ──────────────── */
const WORDMARK_RECTS = runRects(WORDMARK.runs, 'currentColor', 1);

export function BrandWordmark({
  height = 9,
  blink = true,
  className,
}: {
  height?: number;
  blink?: boolean;
  className?: string;
}) {
  return (
    <svg
      className={className ? `brand-wordmark ${className}` : 'brand-wordmark'}
      width={(WORDMARK.width * height) / WORDMARK.height}
      height={height}
      viewBox={`0 0 ${WORDMARK.width} ${WORDMARK.height}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label="bytescape"
    >
      {WORDMARK_RECTS}
      <rect
        x={WORDMARK.cursorX}
        y={1}
        width={3}
        height={7}
        fill="currentColor"
        className={blink ? 'brand-caret' : undefined}
      />
    </svg>
  );
}

/* ── Lockup: mark + wordmark ─────────────────────────────────────────── */
export function BrandLockup({
  markSize = 20,
  wordmarkHeight = 12,
  mono = false,
  className,
}: {
  markSize?: number;
  wordmarkHeight?: number;
  mono?: boolean;
  className?: string;
}) {
  return (
    <span className={className ? `brand-lockup ${className}` : 'brand-lockup'}>
      <BrandMark size={markSize} mono={mono} />
      <BrandWordmark height={wordmarkHeight} />
    </span>
  );
}

/* ── Module icons: XP-beveled colored pixel art ──────────────────────── */
const ICON_RECTS: Record<string, React.ReactNode> = {};
const ICON_RECTS_FULL: Record<string, React.ReactNode> = {};
for (const name of Object.keys(MODULE_ICONS)) {
  ICON_RECTS[name] = colorRunRects(MODULE_ICONS[name], 1);
  ICON_RECTS_FULL[name] = colorRunRects(MODULE_ICONS_FULL[name], 1);
}

export function ModuleIcon({
  name,
  size = 16,
  className,
}: {
  name: string;
  size?: number;
  className?: string;
}) {
  const full = size > 16;
  return (
    <svg
      className={className ? `module-icon ${className}` : 'module-icon'}
      width={size}
      height={size}
      viewBox={full ? '0 0 32 32' : '0 0 16 16'}
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      {full ? ICON_RECTS_FULL[name] : ICON_RECTS[name]}
    </svg>
  );
}
