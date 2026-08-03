import { useState, useCallback, useEffect } from 'react';
import { createPortal } from 'react-dom';
import CoachMark from './CoachMark';
import ImportStep from './ImportStep';

const TOUR_KEY = 'onboarding_complete';
const TOUR_STEP_KEY = 'onboarding_step';

type TourStep = 'interests' | 'import' | 'customize';
const STEPS: TourStep[] = ['interests', 'import', 'customize'];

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
    title: 'Pick your interests',
    description: 'Select interests to automatically update your feeds.',
    primaryAction: 'Pick interests',
    secondaryAction: 'Skip →',
    showSkip: false,
  },
  import: {
    targetSelector: '[data-tour="import-button"]',
    title: 'Import your archive',
    description: 'Import archives from Facebook/Instagram.',
    primaryAction: 'Import now',
    secondaryAction: 'Next',
    showSkip: false,
  },
  customize: {
    targetSelector: '[data-tour="edit-profile"]',
    title: 'Customize your profile',
    description: 'Drag, resize, and theme your widgets.',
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
  const [showImportModal, setShowImportModal] = useState(false);

  const completeTour = useCallback(() => {
    localStorage.setItem(TOUR_KEY, 'true');
    localStorage.removeItem(TOUR_STEP_KEY);
    setActive(false);
    onComplete();
  }, [onComplete]);

  const advanceStep = useCallback(() => {
    // Close any open modals before advancing
    window.dispatchEvent(new Event('bytescape:closeAllModals'));
    const idx = STEPS.indexOf(step);
    if (idx < STEPS.length - 1) {
      const nextStep = STEPS[idx + 1];
      setStep(nextStep);
      localStorage.setItem(TOUR_STEP_KEY, nextStep);
    } else {
      completeTour();
    }
  }, [step, completeTour]);

  const navigateToFeed = useCallback(() => {
    completeTour();
    window.dispatchEvent(new Event('bytescape:navigateToFeed'));
  }, [completeTour]);

  // Save step to localStorage on change
  useEffect(() => {
    if (active) localStorage.setItem(TOUR_STEP_KEY, step);
  }, [step, active]);

  // Auto-expand dropdown for 'import' step
  useEffect(() => {
    if (active && step === 'import') {
      window.dispatchEvent(new CustomEvent('bytescape:tourAction', { detail: { action: 'openDropdown' } }));
    }
  }, [step, active]);

  // Listen for tourAdvance events (e.g. when InterestStep closes)
  useEffect(() => {
    if (!active) return;
    const handler = () => advanceStep();
    window.addEventListener('bytescape:tourAdvance', handler);
    return () => window.removeEventListener('bytescape:tourAdvance', handler);
  }, [active, advanceStep]);

  if (!active) return null;

  const config = STEP_CONFIG[step];

  // Per-step primary action handlers
  const onPrimary = () => {
    if (step === 'interests') {
      // Open the InterestStep modal via InterestWidget
      window.dispatchEvent(new CustomEvent('bytescape:tourAction', { detail: { action: 'openInterests' } }));
    } else if (step === 'import') {
      // Open ImportStep directly (fallback for when ProfileFeed isn't mounted)
      setShowImportModal(true);
    } else if (step === 'customize') {
      // Enter edit mode and complete tour (stay on profile)
      window.dispatchEvent(new Event('bytescape:editProfile'));
      completeTour();
    }
  };

  // Per-step secondary action handlers
  const onSecondary = () => {
    if (step === 'interests') {
      // Skip entire tour, route to feed
      navigateToFeed();
    } else if (step === 'import') {
      // Advance to next step (customize)
      advanceStep();
    } else if (step === 'customize') {
      // Complete tour, route to feed
      navigateToFeed();
    }
  };

  return (
    <>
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
      {showImportModal && createPortal(
        <ImportStep
          onComplete={() => { setShowImportModal(false); advanceStep(); }}
          onSkip={() => { setShowImportModal(false); navigateToFeed(); }}
        />,
        document.body
      )}
    </>
  );
}
