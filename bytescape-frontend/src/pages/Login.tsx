import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { startBlueskyAuth, login, storeTokens } from "../lib/api";

/**
 * Landing / Login page — dual-path entry (FR-27).
 *
 * "Sign in with Bluesky" → OAuth flow (DPoP + PKCE).
 * "Create a Bytescape account" → /signup (native, invite-gated).
 * Returning native users sign in with email/password via the collapsible form.
 */
export function Login() {
  const navigate = useNavigate();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showPasswordLogin, setShowPasswordLogin] = useState(false);
  const [identifier, setIdentifier] = useState("");
  const [password, setPassword] = useState("");

  const handleBlueskySignIn = async () => {
    setLoading(true);
    setError(null);
    try {
      const { authorization_url, state } = await startBlueskyAuth();
      // Store state for callback validation
      sessionStorage.setItem("bytescape_oauth_state", state);
      window.location.href = authorization_url;
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to start sign-in");
      setLoading(false);
    }
  };

  const handlePasswordLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      const resp = await login(identifier, password);
      storeTokens(resp.access_token, resp.refresh_token, resp.user.user_type);
      navigate(`/@${resp.user.username}`, { replace: true });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Sign-in failed");
      setLoading(false);
    }
  };

  const fieldStyle: React.CSSProperties = {
    width: "100%",
    padding: "0.7rem 0.9rem",
    marginBottom: "0.75rem",
    background: "#12122a",
    border: "1px solid #33ff3355",
    borderRadius: "4px",
    color: "#33ff33",
    fontFamily: "'Share Tech Mono', monospace",
    fontSize: "1rem",
    boxSizing: "border-box",
  };

  return (
    <div style={{
      display: "flex",
      flexDirection: "column",
      alignItems: "center",
      justifyContent: "center",
      minHeight: "100vh",
      fontFamily: "'Share Tech Mono', monospace",
      background: "#1a1a2e",
      color: "#33ff33",
      padding: "2rem",
    }}>
      <div style={{ maxWidth: "420px", width: "100%", textAlign: "center" }}>
        <h1 style={{
          fontFamily: "'VT323', monospace",
          fontSize: "2.5rem",
          marginBottom: "0.25rem",
          letterSpacing: "0.15em",
        }}>
          BYTESCAPE
        </h1>
        <p style={{ opacity: 0.6, marginBottom: "2.5rem", fontSize: "0.9rem" }}>
          your home on the open web
        </p>

        {error && (
          <div style={{
            background: "#2a1a1a",
            border: "1px solid #ff3333",
            borderRadius: "4px",
            padding: "0.75rem",
            marginBottom: "1.5rem",
            color: "#ff6666",
            textAlign: "left",
            fontSize: "0.85rem",
          }}>
            ⚠ {error}
          </div>
        )}

        {/* Bluesky OAuth button */}
        <button
          onClick={() => void handleBlueskySignIn()}
          disabled={loading}
          style={{
            width: "100%",
            padding: "0.9rem 1.5rem",
            marginBottom: "0.75rem",
            background: loading ? "#33ff3320" : "#33ff3318",
            border: "1px solid #33ff33",
            borderRadius: "4px",
            color: "#33ff33",
            fontFamily: "'Share Tech Mono', monospace",
            fontSize: "1rem",
            cursor: loading ? "wait" : "pointer",
            transition: "background 0.2s",
          }}
        >
          {loading ? "&gt; CONNECTING..." : "🦋  Sign in with Bluesky"}
        </button>

        {/* Native signup button */}
        <button
          onClick={() => navigate("/signup")}
          style={{
            width: "100%",
            padding: "0.9rem 1.5rem",
            marginBottom: "2rem",
            background: "transparent",
            border: "1px solid #33ff3360",
            borderRadius: "4px",
            color: "#33ff33aa",
            fontFamily: "'Share Tech Mono', monospace",
            fontSize: "1rem",
            cursor: "pointer",
            transition: "border-color 0.2s",
          }}
        >
          📦  Create a Bytescape account
          <br />
          <span style={{ fontSize: "0.75rem", opacity: 0.6 }}>(invite required)</span>
        </button>

        {/* Returning native users: collapsible email/password login */}
        <button
          onClick={() => setShowPasswordLogin((v) => !v)}
          style={{
            background: "transparent",
            border: "none",
            color: "#33ff3388",
            fontFamily: "'Share Tech Mono', monospace",
            fontSize: "0.8rem",
            cursor: "pointer",
            marginBottom: "0.75rem",
          }}
        >
          {showPasswordLogin ? "▾ hide sign-in" : "already have an account? sign in ▸"}
        </button>

        {showPasswordLogin && (
          <form onSubmit={handlePasswordLogin} style={{ marginBottom: "1.5rem" }}>
            <input
              value={identifier}
              onChange={(e) => setIdentifier(e.target.value)}
              placeholder="handle or email"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              required
              style={fieldStyle}
            />
            <input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="password"
              required
              style={fieldStyle}
            />
            <button
              type="submit"
              disabled={loading}
              style={{
                width: "100%",
                padding: "0.7rem 1.5rem",
                background: "#33ff3318",
                border: "1px solid #33ff3360",
                borderRadius: "4px",
                color: "#33ff33",
                fontFamily: "'Share Tech Mono', monospace",
                fontSize: "0.95rem",
                cursor: "pointer",
              }}
            >
              {loading ? "&gt; SIGNING IN..." : "&gt; sign in"}
            </button>
            <a
              href="/reset-password"
              style={{
                display: "block",
                marginTop: "0.5rem",
                color: "#33ff3366",
                fontSize: "0.75rem",
                textDecoration: "underline",
              }}
            >
              forgot your password?
            </a>
          </form>
        )}

        <div style={{ fontSize: "0.8rem", opacity: 0.4, lineHeight: 1.8 }}>
          <div>
            no Bluesky account?{" "}
            <a href="https://bsky.social" target="_blank" rel="noopener noreferrer"
              style={{ color: "#33ff33aa", textDecoration: "underline" }}>
              get one at bsky.social
            </a>
          </div>
        </div>
      </div>
    </div>
  );
}
