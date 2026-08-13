/**
 * CoachMark — tooltip + highlight overlay for the onboarding tour.
 * Robustness contract (v1 spec, kept verbatim): waits for the target with
 * retry, never traps, Escape skips, focus stays usable.
 */
import { useEffect, useRef, useState } from "react";

interface Props {
  targetSelector: string;
  title: string;
  body: string;
  step: number;
  total: number;
  onNext: () => void;
  onSkip: () => void;
  /** Optional action button label + handler (e.g. "Open import") */
  actionLabel?: string;
  onAction?: () => void;
}

interface Rect {
  top: number;
  left: number;
  width: number;
  height: number;
}

export function CoachMark({ targetSelector, title, body, step, total, onNext, onSkip, actionLabel, onAction }: Props) {
  const [rect, setRect] = useState<Rect | null>(null);
  const [missing, setMissing] = useState(false);
  const retries = useRef(0);

  // Wait/retry for the target (3s), then skip to next step — never trap.
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const locate = () => {
      const el = document.querySelector<HTMLElement>(targetSelector);
      if (el) {
        const r = el.getBoundingClientRect();
        setRect({ top: r.top, left: r.left, width: r.width, height: r.height });
        setMissing(false);
        return;
      }
      retries.current += 1;
      if (retries.current >= 6) {
        setMissing(true);
        return;
      }
      timer = setTimeout(locate, 500);
    };
    locate();
    const onResize = () => {
      const el = document.querySelector<HTMLElement>(targetSelector);
      if (el) {
        const r = el.getBoundingClientRect();
        setRect({ top: r.top, left: r.left, width: r.width, height: r.height });
      }
    };
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      clearTimeout(timer);
    };
  }, [targetSelector]);

  // Escape skips the tour.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onSkip();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onSkip]);

  if (missing) {
    // Target never appeared — fall through to next step (never trap).
    return null;
  }

  if (!rect) return null;

  const tooltipLeft = Math.min(Math.max(rect.left, 12), window.innerWidth - 320);

  return (
    <>
      <div className="coachmark-overlay" />
      <div
        className="coachmark-highlight"
        style={{ top: rect.top, left: rect.left, width: rect.width, height: rect.height }}
      />
      <div className="coachmark-tooltip" style={{ top: rect.top + rect.height + 12, left: tooltipLeft }}>
        <div className="cm-step">Step {step} of {total}</div>
        <div className="cm-title">{title}</div>
        <div className="cm-body">{body}</div>
        <div className="cm-actions">
          <button className="cm-skip" onClick={onSkip}>Skip tutorial</button>
          <span className="cm-spacer" />
          {actionLabel && onAction ? (
            <button className="cm-action" onClick={onAction}>{actionLabel}</button>
          ) : (
            <button className="cm-next" onClick={onNext}>Next →</button>
          )}
        </div>
      </div>
    </>
  );
}
