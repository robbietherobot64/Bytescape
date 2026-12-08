import FeedLayout from '../components/FeedLayout';
import { useDocumentTitle } from '../utils/useDocumentTitle';

interface Props {
  onNavigate?: (tab: string) => void;
  onLogout?: () => void;
  onInterests?: () => void;
  activeTab?: string;
  interestsRequest?: number;
}

// Thin wrapper over FeedLayout. The composer modal deliberately does NOT
// live here: this component unmounts away from the Feed tab, so its window
// listener would miss cross-tab `bytescape:openComposer` events and its
// open state would reset on every remount. App (always mounted) owns the
// modal and consumes the event.
export default function FeedScreen({ onNavigate, onLogout, onInterests, activeTab, interestsRequest }: Props) {
  useDocumentTitle('Home');
  return (
    <FeedLayout
      onNavigate={onNavigate}
      onLogout={onLogout}
      onInterests={onInterests}
      activeTab={activeTab}
      interestsRequest={interestsRequest}
    />
  );
}
