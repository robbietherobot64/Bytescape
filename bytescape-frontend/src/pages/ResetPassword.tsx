import { useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { requestPasswordReset, resetPassword, storeTokens } from "../lib/api";

/**
 * Password reset page — two modes:
 * 1. Request mode (no token in URL): user enters email to receive a reset link.
 * 2. Confirm mode (token in URL): user enters new password to complete reset.
 */
export function ResetPassword() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const token = searchParams.get("token");

  // Request mode state
  const [email, setEmail] = useState("");
  const [requestSent, setRequestSent] = useState(false);
  const [devToken, setDevToken] = useState<string | null>(null);

  // Confirm mode state
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");

  // Shared state
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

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

  const handleRequestReset = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      const resp = await requestPasswordReset(email.trim().toLowerCase());
      setRequestSent(true);
      setDevToken(resp.dev_token ?? null);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to request reset");
    } finally {
      setLoading(false);
    }
  };

  const handleConfirmReset = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);

    if (newPassword.length < 8) {
      setError("Password must be at least 8 characters");
      setLoading(false);
      return;
    }
    if (newPassword !== confirmPassword) {
      setError("Passwords do not match");
      setLoading(false);
      return;
    }

    try {
      const resp = await resetPassword(token!, newPassword);
      storeTokens(resp.access_token, resp.refresh_token, resp.user.user_type);
      navigate(`/@${resp.user.username}`, { replace: true });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Password reset failed");
    } finally {
      setLoading(false);
    }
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
          fontSize: "2rem",
          marginBottom: "0.25rem",
          letterSpacing: "0.15em",
        }}>
          {token ? "RESET PASSWORD" : "FORGOT PASSWORD"}
        </h1>
        <p style={{ opacity: 0.6, marginBottom: "2rem", fontSize: "0.85rem" }}>
          {token
            ? "enter your new password below"
            : "enter your email to receive a reset link"}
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

        {/* Confirm mode: token present in URL */}
        {token ? (
          <form onSubmit={handleConfirmReset}>
            <input
              type="password"
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              placeholder="new password (min 8 chars)"
              required
              style={fieldStyle}
            />
            <input
              type="password"
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.target.value)}
              placeholder="confirm new password"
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
                border: "1px solid #33ff33",
                borderRadius: "4px",
                color: "#33ff33",
                fontFamily: "'Share Tech Mono', monospace",
                fontSize: "1rem",
                cursor: loading ? "wait" : "pointer",
                marginTop: "0.5rem",
              }}
            >
              {loading ? "&gt; RESETTING..." : "&gt; reset password"}
            </button>
          </form>
        ) : requestSent ? (
          /* Request mode: confirmation message */
          <div style={{
            background: "#12122a",
            border: "1px solid #33ff3340",
            borderRadius: "4px",
            padding: "1.5rem",
            textAlign: "left",
            fontSize: "0.9rem",
            lineHeight: 1.6,
          }}>
            <p style={{ margin: "0 0 1rem" }}>
              ✓ If an account exists for <strong>{email}</strong>, a password reset
              link has been sent.
            </p>
            <p style={{ margin: "0 0 1rem", opacity: 0.7 }}>
              Check your inbox and click the link to reset your password. The link
              expires in 1 hour.
            </p>
            {devToken && (
              <div style={{
                background: "#2a2a1a",
                border: "1px solid #ffaa33",
                borderRadius: "4px",
                padding: "0.75rem",
                marginTop: "1rem",
                fontSize: "0.8rem",
                color: "#ffaa33",
              }}>
                <strong>Dev mode:</strong> use this token to reset your password:
                <br />
                <code style={{ wordBreak: "break-all" }}>{devToken}</code>
              </div>
            )}
          </div>
        ) : (
          /* Request mode: email input */
          <form onSubmit={handleRequestReset}>
            <input
              type="email"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="your email address"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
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
                border: "1px solid #33ff33",
                borderRadius: "4px",
                color: "#33ff33",
                fontFamily: "'Share Tech Mono', monospace",
                fontSize: "1rem",
                cursor: loading ? "wait" : "pointer",
                marginTop: "0.5rem",
              }}
            >
              {loading ? "&gt; SENDING..." : "&gt; send reset link"}
            </button>
          </form>
        )}

        <div style={{ marginTop: "2rem" }}>
          <a
            href="/login"
            style={{
              color: "#33ff3388",
              textDecoration: "underline",
              fontSize: "0.85rem",
            }}
          >
            ← back to sign in
          </a>
        </div>
      </div>
    </div>
  );
}
