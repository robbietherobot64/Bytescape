import { useState, useEffect } from 'react';
import FeedLayout from '../components/FeedLayout';
import ComposerModal from '../components/ComposerModal';

interface Props {
  onExpandChat?: () => void;
}

export default function FeedScreen({ onExpandChat }: Props) {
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
      <FeedLayout onExpandChat={onExpandChat} />
      {composerOpen && (
        <ComposerModal
          onClose={() => setComposerOpen(false)}
          onPost={handleNewPost}
        />
      )}
    </>
  );
}
