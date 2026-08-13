import { useState } from "react";
import type { ProfileSummary } from "../../lib/types";

interface Props {
  friends: ProfileSummary[];
}

type Tab = "friends" | "chat";

/**
 * SocialPanel — right panel with FRIENDS/CHAT tabs.
 * No fake presence dots (v2 defect #9 fix).
 * Avatars rendered for all rows (mutuals and non-mutuals).
 */
export function SocialPanel({ friends }: Props) {
  const [tab, setTab] = useState<Tab>("friends");
  const [expanded, setExpanded] = useState(false);

  const mutuals = friends.filter((f) => f.is_mutual);
  const nonMutuals = friends.filter((f) => !f.is_mutual);

  const avatarInitial = (handle: string) => {
    const clean = handle.replace(/^@/, "");
    return clean.charAt(0).toUpperCase() || "?";
  };

  return (
    <div className={`social-panel${expanded ? " expanded" : ""}`}>
      <div className="social-tabs">
        <button
          className={`social-tab${tab === "friends" ? " active" : ""}`}
          onClick={() => setTab("friends")}
        >
          Friends
        </button>
        <button
          className={`social-tab${tab === "chat" ? " active" : ""}`}
          onClick={() => setTab("chat")}
        >
          Chat
        </button>
      </div>
      <div className="social-content">
        {tab === "friends" ? (
          <>
            {mutuals.length === 0 && nonMutuals.length === 0 && (
              <div className="social-empty">
                No friends yet. Follow people to see them here.
              </div>
            )}
            {mutuals.map((f) => (
              <div
                key={f.did}
                className="friend-row"
                onClick={() =>
                  document.dispatchEvent(
                    new CustomEvent("bytescape:viewProfile", {
                      detail: { did: f.did, handle: f.handle },
                    }),
                  )
                }
              >
                <div className="fr-avatar">
                  {f.avatar_url ? (
                    <img src={f.avatar_url} alt="" />
                  ) : (
                    <div className="avatar-fallback">
                      {avatarInitial(f.handle)}
                    </div>
                  )}
                </div>
                <div className="fr-info">
                  <div className="fr-name">
                    {f.display_name ?? f.handle}
                  </div>
                  <div className="fr-handle">@{f.handle}</div>
                </div>
              </div>
            ))}
            {nonMutuals.map((f) => (
              <div
                key={f.did}
                className="friend-row non-mutual"
                onClick={() =>
                  document.dispatchEvent(
                    new CustomEvent("bytescape:viewProfile", {
                      detail: { did: f.did, handle: f.handle },
                    }),
                  )
                }
              >
                <div className="fr-avatar">
                  {f.avatar_url ? (
                    <img src={f.avatar_url} alt="" />
                  ) : (
                    <div className="avatar-fallback">
                      {avatarInitial(f.handle)}
                    </div>
                  )}
                </div>
                <div className="fr-info">
                  <div className="fr-name">
                    {f.display_name ?? f.handle}
                  </div>
                  <div className="fr-handle">@{f.handle}</div>
                </div>
              </div>
            ))}
          </>
        ) : (
          <div className="social-empty">Chat — coming soon</div>
        )}
      </div>
      <button
        className="social-expand-btn"
        onClick={() => setExpanded(!expanded)}
        aria-label={expanded ? "Collapse chat" : "Expand chat"}
      >
        ⛶
      </button>
    </div>
  );
}
