import { useState, useCallback, useEffect } from 'react';
import CoachMark from './CoachMark';

const TOUR_KEY = 'onboarding_complete';
const TOUR_STEP_KEY = 'onboarding_step';

type TourStep = 'interests' | 'post' | 'import' | 'customize';
const STEPS: TourStep[] = ['interests', 'post', 'import', 'customize'];

interface Props {
  onComplete: () => void;
}

export default function OnboardingTour({ onComplete }: Props) {
  const [active, setActive] = useState(false);
  const [step, setStep] = useState<TourStep>(() => {
    const saved = localStorage.getItem(TOUR_STEP_KEY);
    if (saved && STEPS.includes(saved as TourStep)) return saved as TourStep;
    return 'interests';
  });
  const [onProfilePage, setOnProfilePage] = useState(false);

  // Check if tour is already complete
  useEffect(() => {
    if (localStorage.getItem(TOUR_KEY) === 'true') return;
    const checkProfile = () => {
      const isProfileTab = document.querySelector('[data-tab="Profile"]');
      const isOwnProfile = !window.location.pathname.includes('/@');
      setOnProfilePage(!!isProfileTab || isOwnProfile);
    };
    checkProfile();
  }, []);

  // Watch for tab changes — activate tour when Profile tab is shown
  useEffect(() => {
    if (localStorage.getItem(TOUR_KEY) === 'true') return;

    const handler = () => {
      const profileWidgets = document.querySelector('.profile-screen');
      if (profileWidgets) {
        setOnProfilePage(true);
        setActive(true);
      } else {
        setOnProfilePage(false);
        setActive(false);
      }
    };

    handler();
    const observer = new MutationObserver(handler);
    observer.observe(document.body, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, []);

  const completeTour = useCallback(() => {
    localStorage.setItem(TOUR_KEY, 'true');
    localStorage.removeItem(TOUR_STEP_KEY);
    setActive(false);
    onComplete();
  }, [onComplete]);

  const skipToFeed = useCallback(() => {
    completeTour();
    window.dispatchEvent(new Event('bytescape:navigateToFeed'));
  }, [completeTour]);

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

  if (!active || !onProfilePage) return null;

  const stepConfig: Record<TourStep, {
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
      targetSelector: '[data-tour="import-button"]',
      title: 'Make posts',
      description: '1. Make posts to Bluesky directly from your profile.',
      primaryAction: 'Next',
      secondaryAction: 'Skip to feed →',
      showSkip: true,
    },
    import: {
      targetSelector: '[data-tour="import-button"]',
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

  const config = stepConfig[step];

  const handlePrimary = () => {
    if (step === 'customize') {
      window.dispatchEvent(new Event('bytescape:editProfile'));
      advanceStep();
    } else {
      advanceStep();
    }
  };

  const handleSecondary = () => {
    if (step === 'customize') {
      completeTour();
      window.dispatchEvent(new Event('bytescape:navigateToFeed'));
    } else {
      skipToFeed();
    }
  };

  return (
    <CoachMark
      targetSelector={config.targetSelector}
      title={config.title}
      description={config.description}
      primaryAction={config.primaryAction}
      secondaryAction={config.secondaryAction}
      onPrimary={handlePrimary}
      onSecondary={handleSecondary}
      onSkip={config.showSkip ? skipToFeed : undefined}
    />
  );
}
