import { useState } from 'react';
import FeedLayout from '../components/FeedLayout';
import ComposerModal from '../components/ComposerModal';

interface Props {
  onExpandChat?: () => void;
}

export default function FeedScreen({ onExpandChat }: Props) {
  const [composerOpen, setComposerOpen] = useState(false);

  const handleNewPost = () => {
    window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
  };

  return (
    <>
      <FeedLayout onExpandChat={onExpandChat} />
      <button
        className="composer-fab"
        onClick={() => setComposerOpen(true)}
        aria-label="Compose post"
      >
        <span className="composer-fab-icon">+</span>
      </button>
      {composerOpen && (
        <ComposerModal
          onClose={() => setComposerOpen(false)}
          onPost={handleNewPost}
        />
      )}
    </>
  );
}
