import { useState } from "react";
import type { ProfileSummary } from "../../lib/types";

interface Props {
  friends: ProfileSummary[];
}

type Tab = "friends" | "chat";

/**
 * SocialPanel — right panel with FRIENDS/CHAT tabs.
 * No fake presence dots (v2 defect #9 fix).
 */
export function SocialPanel({ friends }: Props) {
  const [tab, setTab] = useState<Tab>("friends");
  const [expanded, setExpanded] = useState(false);

  const mutuals = friends.filter((f) => f.is_mutual);
  const nonMutuals = friends.filter((f) => !f.is_mutual);

  return (
    <div className="social-panel" style={expanded ? { position: "fixed", top: "var(--tab-bar-height)", right: 0, bottom: 0, zIndex: 600, width: 320, boxShadow: "var(--shadow-drawer)" } : undefined}>
      <div className="social-tabs">
        <button className={`social-tab${tab === "friends" ? " active" : ""}`} onClick={() => setTab("friends")}>Friends</button>
        <button className={`social-tab${tab === "chat" ? " active" : ""}`} onClick={() => setTab("chat")}>Chat</button>
      </div>
      <div className="social-content">
        {tab === "friends" ? (
          <>
            {mutuals.length === 0 && nonMutuals.length === 0 && (
              <div style={{ padding: 24, textAlign: "center", color: "var(--text-muted)", fontSize: 12 }}>
                No friends yet. Follow people to see them here.
              </div>
            )}
            {mutuals.map((f) => (
              <div
                key={f.did}
                className="friend-row"
                onClick={() => document.dispatchEvent(new CustomEvent("bytescape:viewProfile", { detail: { did: f.did, handle: f.handle } }))}
              >
                <div className="fr-avatar">
                  {f.avatar_url ? <img src={f.avatar_url} alt="" /> : null}
                </div>
                <div className="fr-info">
                  <div className="fr-name">{f.display_name ?? f.handle}</div>
                  <div className="fr-handle">@{f.handle}</div>
                </div>
              </div>
            ))}
            {nonMutuals.map((f) => (
              <div
                key={f.did}
                className="friend-row non-mutual"
                onClick={() => document.dispatchEvent(new CustomEvent("bytescape:viewProfile", { detail: { did: f.did, handle: f.handle } }))}
              >
                <div className="fr-avatar" />
                <div className="fr-info">
                  <div className="fr-name">{f.display_name ?? f.handle}</div>
                  <div className="fr-handle">@{f.handle}</div>
                </div>
              </div>
            ))}
          </>
        ) : (
          <div style={{ padding: 24, textAlign: "center", color: "var(--text-muted)", fontSize: 12 }}>
            Chat — coming soon
          </div>
        )}
      </div>
      <button
        style={{ position: "absolute", bottom: 8, right: 8, fontSize: 18, color: "var(--text-muted)", padding: 4 }}
        onClick={() => setExpanded(!expanded)}
        aria-label={expanded ? "Collapse chat" : "Expand chat"}
      >
        ⛶
      </button>
    </div>
  );
}
