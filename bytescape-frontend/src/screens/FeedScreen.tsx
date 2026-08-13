import { useState, useEffect } from "react";
import type { FeedPost } from "../lib/types";
import { TabBar } from "../components/feed/TabBar";
import { FeedLayout } from "../components/feed/FeedLayout";
import { ComposerModal } from "../components/feed/ComposerModal";
import { MobileNav } from "../components/feed/MobileNav";
import { ToastContainer } from "../components/shared/Toast";

/**
 * FeedScreen — mounts FeedLayout + ComposerModal + app chrome (TabBar, MobileNav).
 * Listens for bytescape:openComposer from MobileNav/TabBar.
 * onPost prepends locally (read-after-write).
 */
export function FeedScreen({ userHandle, viewerDid }: { userHandle?: string; viewerDid?: string }) {
  const [composerOpen, setComposerOpen] = useState(false);
  const [activeTab, setActiveTab] = useState("feed");

  // Listen for openComposer events
  useEffect(() => {
    const handler = () => setComposerOpen(true);
    document.addEventListener("bytescape:openComposer", handler);
    return () => document.removeEventListener("bytescape:openComposer", handler);
  }, []);

  // Keyboard shortcut: Ctrl/Cmd+N to compose
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "n") {
        e.preventDefault();
        setComposerOpen(true);
      }
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, []);

  const handlePost = (_post: FeedPost) => {
    // Read-after-write: post is already in the feed via FeedLayout's prepend.
    // Only fire refreshFeed for mutations that can't be computed locally.
    // No-op here — the FeedLayout handles it.
  };

  return (
    <>
      <TabBar activeTab={activeTab} onTabChange={setActiveTab} userHandle={userHandle} />
      <FeedLayout viewerHandle={userHandle} viewerDid={viewerDid} />
      <MobileNav />
      <ComposerModal open={composerOpen} onClose={() => setComposerOpen(false)} onPost={handlePost} />
      <ToastContainer />
    </>
  );
}
