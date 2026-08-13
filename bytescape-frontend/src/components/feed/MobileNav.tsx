/**
 * MobileNav — bottom nav for ≤900px. Feed · Media · ＋ · Search · Profile
 * Centered accent composer button dispatches bytescape:openComposer.
 */
import { useNavigate } from "react-router-dom";

export function MobileNav() {
  const navigate = useNavigate();
  return (
    <nav className="mobile-nav" role="navigation" aria-label="Main navigation">
      <div className="mobile-nav-items">
        <button className="mobile-nav-item" onClick={() => navigate("/")}>
          <span>📰</span>
          <span className="mn-label">Feed</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/media")}>
          <span>📷</span>
          <span className="mn-label">Media</span>
        </button>
        <button className="mobile-nav-item composer-btn" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openComposer"))} aria-label="Compose post">
          ＋
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/search")}>
          <span>🔍</span>
          <span className="mn-label">Search</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/events")}>
          <span>📅</span>
          <span className="mn-label">Events</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/exchange")}>
          <span>🏪</span>
          <span className="mn-label">Exchange</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/games")}>
          <span>🎮</span>
          <span className="mn-label">Games</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/chat")}>
          <span>💬</span>
          <span className="mn-label">Chat</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/forums")}>
          <span>🗂</span>
          <span className="mn-label">Forums</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/following")}>
          <span>👥</span>
          <span className="mn-label">Following</span>
        </button>
        <button className="mobile-nav-item" onClick={() => navigate("/accounts")}>
          <span>🗝</span>
          <span className="mn-label">Accounts</span>
        </button>
        <button className="mobile-nav-item" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:viewProfile"))}>
          <span>👤</span>
          <span className="mn-label">Profile</span>
        </button>
      </div>
    </nav>
  );
}
