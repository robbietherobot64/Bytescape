/**
 * MobileNav — bottom nav for ≤900px. Feed · Profile · ＋ · Chat · More
 * Centered accent composer button dispatches bytescape:openComposer.
 */
export function MobileNav() {
  return (
    <nav className="mobile-nav" role="navigation" aria-label="Main navigation">
      <div className="mobile-nav-items">
        <button className="mobile-nav-item active" onClick={() => {}}>
          <span>📰</span>
          <span className="mn-label">Feed</span>
        </button>
        <button className="mobile-nav-item" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:viewProfile"))}>
          <span>👤</span>
          <span className="mn-label">Profile</span>
        </button>
        <button className="mobile-nav-item composer-btn" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openComposer"))} aria-label="Compose post">
          ＋
        </button>
        <button className="mobile-nav-item" onClick={() => {}}>
          <span>💬</span>
          <span className="mn-label">Chat</span>
        </button>
        <button className="mobile-nav-item" onClick={() => {}}>
          <span>☰</span>
          <span className="mn-label">More</span>
        </button>
      </div>
    </nav>
  );
}
