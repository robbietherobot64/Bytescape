/**
 * OnboardingTour — the 3-step coach-mark tour (interests → import → customize).
 * Robustness contract (v1 spec, kept verbatim): wait/retry 3s, never trap,
 * localStorage step persistence, pause/resume on nav, Skip always available.
 * Drives the UI through the retained custom-event bus (bytescape:tourAction).
 */
import { useCallback, useEffect, useState } from "react";
import { CoachMark } from "./CoachMark";

const STORAGE_KEY = "bytescape_onboarding_complete";
const STEP_KEY = "bytescape_onboarding_step";

export interface TourStep {
  id: string;
  target: string;
  title: string;
  body: string;
  actionLabel?: string;
  actionEvent?: string;
}

const TOUR_STEPS: TourStep[] = [
  {
    id: "interests",
    target: "[data-tour='interests']",
    title: "Pick your interests",
    body: "Add interests to your profile — they show up as tags and help you find your people.",
  },
  {
    id: "import",
    target: "[data-tour='import-button']",
    title: "Import your archive",
    body: "Bring your old posts from Facebook, Instagram, or Threads into your profile feed.",
    actionLabel: "Open import",
    actionEvent: "bytescape:openImport",
  },
  {
    id: "customize",
    target: "[data-tour='edit-profile']",
    title: "Make it yours",
    body: "Edit your profile, drag widgets around, and theme everything. This is your home on the open web.",
    actionLabel: "Edit profile",
    actionEvent: "bytescape:openEditProfile",
  },
];

interface Props {
  /** Only mount for the owner's own profile (no handle param). */
  enabled: boolean;
  onComplete: () => void;
}

export function OnboardingTour({ enabled, onComplete }: Props) {
  const [stepIndex, setStepIndex] = useState<number>(() => {
    const stored = localStorage.getItem(STEP_KEY);
    const parsed = stored ? Number(stored) : 0;
    return Number.isFinite(parsed) && parsed >= 0 && parsed < TOUR_STEPS.length ? parsed : 0;
  });
  const [paused, setPaused] = useState(false);

  const complete = useCallback(() => {
    localStorage.setItem(STORAGE_KEY, "true");
    localStorage.removeItem(STEP_KEY);
    onComplete();
  }, [onComplete]);

  const skip = useCallback(() => {
    complete();
  }, [complete]);

  const next = useCallback(() => {
    setStepIndex((prev) => {
      const n = prev + 1;
      if (n >= TOUR_STEPS.length) {
        complete();
        return prev;
      }
      localStorage.setItem(STEP_KEY, String(n));
      return n;
    });
  }, [complete]);

  // Pause/resume on navigation (visibility change) — never trap.
  useEffect(() => {
    const onVis = () => setPaused(document.hidden);
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  // Tour action events drive the UI (retained event bus).
  useEffect(() => {
    const step = TOUR_STEPS[stepIndex];
    if (!step?.actionEvent) return;
    const eventName = step.actionEvent;
    const handler = () => {
      // The action opened; advance after a beat so the user sees the result.
      setTimeout(() => next(), 1200);
    };
    document.addEventListener(eventName, handler);
    return () => document.removeEventListener(eventName, handler);
  }, [stepIndex, next]);

  if (!enabled || paused) return null;

  const step = TOUR_STEPS[stepIndex];
  if (!step) return null;

  return (
    <CoachMark
      targetSelector={step.target}
      title={step.title}
      body={step.body}
      step={stepIndex + 1}
      total={TOUR_STEPS.length}
      onNext={next}
      onSkip={skip}
      actionLabel={step.actionLabel}
      onAction={step.actionEvent ? () => document.dispatchEvent(new CustomEvent(step.actionEvent!)) : undefined}
    />
  );
}

/** Has the tour been completed for this browser? */
export function isTourComplete(): boolean {
  return localStorage.getItem("bytescape_onboarding_complete") === "true";
}
