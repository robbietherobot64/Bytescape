import { useState, useCallback, useEffect } from 'react';
import CoachMark from './CoachMark';

const TOUR_KEY = 'onboarding_complete';
const TOUR_STEP_KEY = 'onboarding_step';

type TourStep = 'interests' | 'post' | 'import' | 'customize';
const STEPS: TourStep[] = ['interests', 'post', 'import', 'customize'];

const STEP_CONFIG: Record<TourStep, {
  targetSelector: string;
  title: string;
  description: string;
  primaryAction: string;
  secondaryAction: string;
  showSkip: boolean;
}> = {
  interests: {
    targetSelector: '[data-tour="interests"]',
    title: 'Select interests',
    description: 'Select interests to automatically update your feeds and hashtag subscriptions.',
    primaryAction: 'Next',
    secondaryAction: 'Skip to feed →',
    showSkip: true,
  },
  post: {
    targetSelector: '[data-tour="post-option"]',
    title: 'Make posts',
    description: '1. Make posts to Bluesky directly from your profile.',
    primaryAction: 'Next',
    secondaryAction: 'Skip to feed →',
    showSkip: true,
  },
  import: {
    targetSelector: '[data-tour="import-option"]',
    title: 'Import archives',
    description: '2. Import archives from your social media accounts across the web (Facebook/Instagram for now, more coming soon).',
    primaryAction: 'Next',
    secondaryAction: 'Skip to feed →',
    showSkip: true,
  },
  customize: {
    targetSelector: '[data-tour="edit-profile"]',
    title: 'Customize your profile',
    description: 'Customize your profile or themes.',
    primaryAction: 'Customize',
    secondaryAction: 'Go to feed →',
    showSkip: false,
  },
};

interface Props {
  onComplete: () => void;
}

export default function OnboardingTour({ onComplete }: Props) {
  const [active, setActive] = useState(() => localStorage.getItem(TOUR_KEY) !== 'true');
  const [step, setStep] = useState<TourStep>(() => {
    const saved = localStorage.getItem(TOUR_STEP_KEY);
    if (saved && STEPS.includes(saved as TourStep)) return saved as TourStep;
    return 'interests';
  });


  const completeTour = useCallback(() => {
    localStorage.setItem(TOUR_KEY, 'true');
    localStorage.removeItem(TOUR_STEP_KEY);
    setActive(false);
    onComplete();
  }, [onComplete]);

  const advanceStep = useCallback(() => {
    const idx = STEPS.indexOf(step);
    if (idx < STEPS.length - 1) {
      const nextStep = STEPS[idx + 1];
      setStep(nextStep);
      localStorage.setItem(TOUR_STEP_KEY, nextStep);
    } else {
      completeTour();
      window.dispatchEvent(new Event('bytescape:navigateToFeed'));
    }
  }, [step, completeTour]);

  // Save step to localStorage on change
  useEffect(() => {
    if (active) localStorage.setItem(TOUR_STEP_KEY, step);
  }, [step, active]);

  // Auto-expand dropdown for 'post' and 'import' steps
  useEffect(() => {
    if (active && (step === 'post' || step === 'import')) {
      window.dispatchEvent(new CustomEvent('bytescape:tourAction', { detail: { action: 'openDropdown' } }));
    }
  }, [step, active]);

  if (!active) return null;

  const config = STEP_CONFIG[step];

  const navigateToFeed = () => {
    completeTour();
    window.dispatchEvent(new Event('bytescape:navigateToFeed'));
  };

  const onPrimary = step === 'customize'
    ? () => {
        window.dispatchEvent(new Event('bytescape:editProfile'));
        completeTour(); // marks tour complete, does NOT navigate to feed
      }
    : advanceStep;

  const onSecondary = step === 'customize'
    ? navigateToFeed
    : navigateToFeed;

  return (
    <CoachMark
      targetSelector={config.targetSelector}
      title={config.title}
      description={config.description}
      primaryAction={config.primaryAction}
      secondaryAction={config.secondaryAction}
      onPrimary={onPrimary}
      onSecondary={onSecondary}
      onSkip={config.showSkip ? navigateToFeed : undefined}
    />
  );
}
