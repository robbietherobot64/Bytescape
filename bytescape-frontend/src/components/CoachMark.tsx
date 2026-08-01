import { useEffect, useRef, useState } from 'react';

export interface CoachMarkProps {
  targetSelector: string;
  title: string;
  description: string;
  primaryAction: string;
  secondaryAction: string;
  onPrimary: () => void;
  onSecondary: () => void;
  onSkip: () => void;
}

export default function CoachMark({
  targetSelector,
  title,
  description,
  primaryAction,
  secondaryAction,
  onPrimary,
  onSecondary,
  onSkip,
}: CoachMarkProps) {
  const [targetEl, setTargetEl] = useState<HTMLElement | null>(null);
  const [position, setPosition] = useState<{ top: number; left: number; arrow: 'top' | 'bottom' | 'left' | 'right' }>({ top: 0, left: 0, arrow: 'bottom' });
  const tooltipRef = useRef<HTMLDivElement>(null);
  const retryRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Wait/retry for target element
  useEffect(() => {
    let attempts = 0;
    const maxAttempts = 6; // 3 seconds at 500ms intervals
    let cancelled = false;

    const findTarget = () => {
      if (cancelled) return;
      const el = document.querySelector(targetSelector) as HTMLElement | null;
      if (el) {
        setTargetEl(el);
      } else if (attempts < maxAttempts) {
        attempts++;
        retryRef.current = setTimeout(findTarget, 500);
      }
    };

    findTarget();
    return () => {
      cancelled = true;
      if (retryRef.current) clearTimeout(retryRef.current);
    };
  }, [targetSelector]);

  // Calculate position when target is found — also raise target z-index above overlay
  useEffect(() => {
    if (!targetEl || !tooltipRef.current) return;

    // Raise target element above overlay so it's clickable
    const prevZIndex = targetEl.style.zIndex;
    const prevPosition = targetEl.style.position;
    targetEl.style.zIndex = '10001';
    if (!prevPosition || prevPosition === 'static') {
      targetEl.style.position = 'relative';
    }

    const calculate = () => {
      const rect = targetEl.getBoundingClientRect();
      const tooltip = tooltipRef.current;
      if (!tooltip) return;

      const tooltipRect = tooltip.getBoundingClientRect();
      const padding = 12;
      const gap = 8;

      // Try below first, then above, then left, then right
      let top = rect.bottom + gap;
      let left = rect.left + rect.width / 2 - tooltipRect.width / 2;
      let arrow: 'top' | 'bottom' | 'left' | 'right' = 'top';

      // If below would go off screen, try above
      if (top + tooltipRect.height > window.innerHeight - padding) {
        top = rect.top - gap - tooltipRect.height;
        arrow = 'bottom';
      }

      // If above would go off screen, try right
      if (top < padding) {
        top = rect.top + rect.height / 2 - tooltipRect.height / 2;
        left = rect.right + gap;
        arrow = 'left';
      }

      // Clamp horizontal
      if (left < padding) left = padding;
      if (left + tooltipRect.width > window.innerWidth - padding) {
        left = window.innerWidth - padding - tooltipRect.width;
      }

      setPosition({ top: Math.max(padding, top), left, arrow });
    };

    calculate();
    // Recalculate on resize
    window.addEventListener('resize', calculate);
    return () => {
      window.removeEventListener('resize', calculate);
      // Restore target element z-index
      targetEl.style.zIndex = prevZIndex;
      targetEl.style.position = prevPosition;
    };
  }, [targetEl]);

  if (!targetEl) {
    // Target not found after retries — skip this step
    onSkip();
    return null;
  }

  const rect = targetEl.getBoundingClientRect();

  return (
    <>
      {/* Dark overlay — does NOT block clicks, does NOT dismiss on click */}
      <div
        style={{
          position: 'fixed',
          inset: 0,
          background: 'rgba(0, 0, 0, 0.6)',
          zIndex: 9998,
          pointerEvents: 'none',
        }}
      />

      {/* Highlight cutout around target */}
      <div
        style={{
          position: 'fixed',
          top: rect.top - 4,
          left: rect.left - 4,
          width: rect.width + 8,
          height: rect.height + 8,
          border: '2px solid var(--accent)',
          borderRadius: 6,
          boxShadow: '0 0 16px var(--accent), 0 0 32px rgba(0, 255, 65, 0.2)',
          zIndex: 9999,
          pointerEvents: 'none',
          transition: 'all 0.3s ease',
        }}
      />

      {/* Tooltip */}
      <div
        ref={tooltipRef}
        style={{
          position: 'fixed',
          top: position.top,
          left: position.left,
          zIndex: 10000,
          background: 'var(--bg-secondary, #1a1a2e)',
          border: '1px solid var(--accent)',
          borderRadius: 8,
          padding: '16px 20px',
          maxWidth: 320,
          minWidth: 260,
          boxShadow: '0 4px 24px rgba(0, 0, 0, 0.5), 0 0 8px var(--accent-dim)',
          fontFamily: 'var(--font-mono)',
          fontSize: 13,
        }}
      >
        {/* Arrow indicator */}
        {position.arrow === 'top' && (
          <div style={{
            position: 'absolute',
            top: -6,
            left: '50%',
            transform: 'translateX(-50%) rotate(45deg)',
            width: 10,
            height: 10,
            background: 'var(--bg-secondary, #1a1a2e)',
            borderTop: '1px solid var(--accent)',
            borderLeft: '1px solid var(--accent)',
          }} />
        )}
        {position.arrow === 'bottom' && (
          <div style={{
            position: 'absolute',
            bottom: -6,
            left: '50%',
            transform: 'translateX(-50%) rotate(45deg)',
            width: 10,
            height: 10,
            background: 'var(--bg-secondary, #1a1a2e)',
            borderBottom: '1px solid var(--accent)',
            borderRight: '1px solid var(--accent)',
          }} />
        )}

        <div style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--accent)', marginBottom: 8 }}>
          {title}
        </div>
        <p style={{ color: 'var(--text-muted)', margin: '0 0 16px', lineHeight: 1.5 }}>
          {description}
        </p>

        <div style={{ display: 'flex', gap: 8 }}>
          <button
            className="btn"
            onClick={onPrimary}
            style={{
              background: 'var(--accent)',
              color: '#000',
              border: 'none',
              fontWeight: 600,
              fontSize: 12,
              padding: '8px 14px',
            }}
          >
            {primaryAction}
          </button>
          <button
            className="btn"
            onClick={onSecondary}
            style={{
              background: 'transparent',
              border: '1px solid var(--text-muted)',
              color: 'var(--text-muted)',
              fontSize: 12,
              padding: '8px 14px',
            }}
          >
            {secondaryAction}
          </button>
        </div>

        <div style={{ marginTop: 12, borderTop: '1px solid var(--border-color)', paddingTop: 10 }}>
          <button
            className="btn-link"
            onClick={onSkip}
            style={{ color: 'var(--text-muted)', fontSize: 12, padding: 0 }}
          >
            Skip tutorial →
          </button>
        </div>
      </div>
    </>
  );
}
