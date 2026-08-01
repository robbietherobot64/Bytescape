import { useState, useCallback, useEffect } from 'react';
import CoachMark from './CoachMark';
import InterestStep from './InterestStep';
import ImportStep from './ImportStep';

const TOUR_KEY = 'onboarding_complete';
const TOUR_STEP_KEY = 'onboarding_step';

type TourStep = 'interests' | 'import' | 'customize';
const STEPS: TourStep[] = ['interests', 'import', 'customize'];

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
  const [showInterestModal, setShowInterestModal] = useState(false);
  const [showImportModal, setShowImportModal] = useState(false);
  const [onProfilePage, setOnProfilePage] = useState(false);

  // Check if tour is already complete
  useEffect(() => {
    if (localStorage.getItem(TOUR_KEY) === 'true') {
      return;
    }
    // Check if we're on the profile page (own profile, no username in URL)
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
      const profileWidgets = document.querySelector('.profile-screen-widgets');
      if (profileWidgets) {
        setOnProfilePage(true);
        setActive(true);
      } else {
        setOnProfilePage(false);
        setActive(false);
      }
    };

    // Check initially
    handler();

    // Watch for DOM changes (tab switching)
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

  const skipTour = useCallback(() => {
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
      // Last step — go to feed
      completeTour();
      window.dispatchEvent(new Event('bytescape:navigateToFeed'));
    }
  }, [step, completeTour]);

  // Save step to localStorage on change
  useEffect(() => {
    if (active) {
      localStorage.setItem(TOUR_STEP_KEY, step);
    }
  }, [step, active]);

  if (!active || !onProfilePage) return null;

  const stepConfig = {
    interests: {
      targetSelector: '[data-tour="interests"]',
      title: 'Pick your interests',
      description: 'Select interests to automatically update your feeds and hashtag subscriptions.',
      primaryAction: 'Pick interests',
      secondaryAction: 'Next',
    },
    import: {
      targetSelector: '[data-tour="import"]',
      title: 'Import your archive',
      description: 'Import archives from Facebook and Instagram to populate your feed with your history.',
      primaryAction: 'Import now',
      secondaryAction: 'Next',
    },
    customize: {
      targetSelector: '[data-tour="edit-profile"]',
      title: 'Customize your profile',
      description: 'Customize your profile or themes to make your page your own.',
      primaryAction: 'Customize',
      secondaryAction: 'Go to feed',
    },
  };

  const config = stepConfig[step];

  const handlePrimary = () => {
    if (step === 'interests') {
      setShowInterestModal(true);
    } else if (step === 'import') {
      setShowImportModal(true);
    } else if (step === 'customize') {
      window.dispatchEvent(new Event('bytescape:editProfile'));
      completeTour(); // Complete tour but stay on profile — don't navigate to feed
    }
  };

  const handleSecondary = () => {
    if (step === 'customize') {
      completeTour();
      window.dispatchEvent(new Event('bytescape:navigateToFeed'));
    } else {
      advanceStep();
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
        onPrimary={handlePrimary}
        onSecondary={handleSecondary}
        onSkip={skipTour}
      />

      {showInterestModal && (
        <InterestStep
          onComplete={() => {
            setShowInterestModal(false);
            advanceStep();
          }}
          onSkip={() => {
            setShowInterestModal(false);
            skipTour();
          }}
        />
      )}

      {showImportModal && (
        <ImportStep
          onComplete={() => {
            setShowImportModal(false);
            advanceStep();
          }}
          onSkip={() => {
            setShowImportModal(false);
            skipTour();
          }}
        />
      )}
    </>
  );
}
