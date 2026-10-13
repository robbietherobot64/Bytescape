import { useState, useEffect } from 'react';
import FeedLayout from '../components/FeedLayout';
import ComposerModal from '../components/ComposerModal';

interface Props {
  onExpandChat?: () => void;
  onNavigate?: (tab: string) => void;
  onLogout?: () => void;
  onInterests?: () => void;
  activeTab?: string;
}

export default function FeedScreen({ onExpandChat, onNavigate, onLogout, onInterests, activeTab }: Props) {
  const [composerOpen, setComposerOpen] = useState(false);

  useEffect(() => {
    const handler = () => setComposerOpen(true);
    window.addEventListener('bytescape:openComposer', handler);
    return () => window.removeEventListener('bytescape:openComposer', handler);
  }, []);

  const handleNewPost = () => {
    window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
  };

  return (
    <>
      <FeedLayout
        onExpandChat={onExpandChat}
        onNavigate={onNavigate}
        onLogout={onLogout}
        onInterests={onInterests}
        activeTab={activeTab}
      />
      {composerOpen && (
        <ComposerModal
          onClose={() => setComposerOpen(false)}
          onPost={handleNewPost}
        />
      )}
    </>
  );
}
