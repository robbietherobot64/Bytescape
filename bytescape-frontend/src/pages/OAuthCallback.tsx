import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { storeTokens, getCurrentUser, type AuthUser } from "../lib/api";
import { TerminalBoot } from "../components/TerminalBoot";

/**
 * OAuth callback page (spec: onboarding-login.md §2.3).
 *
 * After Bluesky authorizes the user, the backend redirects here with tokens
 * in the URL fragment (#access_token=...&refresh_token=...&user_type=bluesky).
 *
 * This page extracts the tokens, stores them, runs the v2-corrected
 * TerminalBoot animation, and redirects to the app. Errors return to
 * /login with a retryable message — the callback never traps the user.
 */
export function OAuthCallback() {
  const navigate = useNavigate();
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState("Completing sign-in...");
  const [authenticated, setAuthenticated] = useState(false);

  useEffect(() => {
    let bootTimer: number | undefined;

    const handleCallback = async () => {
      // Check for error in query params (from backend redirect)
      const searchParams = new URLSearchParams(window.location.search);
      const queryError = searchParams.get("error") ?? searchParams.get("oauth_error");
      if (queryError) {
        setError(searchParams.get("error_description") || queryError);
        return;
      }

      // Extract tokens from URL hash fragment
      const hash = window.location.hash.slice(1);
      if (!hash) {
        setError("No authentication data received. Please try signing in again.");
        return;
      }

      const hashParams = new URLSearchParams(hash);
      const accessToken = hashParams.get("access_token");
      const refreshToken = hashParams.get("refresh_token");
      const userType = hashParams.get("user_type");

      if (!accessToken || !refreshToken) {
        setError("Missing authentication tokens. Please try signing in again.");
        return;
      }

      try {
        setStatus("Verifying your account...");
        storeTokens(accessToken, refreshToken, userType ?? undefined);

        // Verify the token works by fetching the user
        const user: AuthUser = await getCurrentUser(accessToken);
        setStatus(`Welcome, ${user.display_name || user.username}!`);
        setAuthenticated(true);

        // Clear the hash from the URL
        window.history.replaceState(null, "", "/oauth/callback");

        // TerminalBoot plays, then navigates to the user's profile.
        bootTimer = window.setTimeout(() => navigate(`/@${user.username}`), 3800);
      } catch {
        setError("Failed to verify your account. Please try signing in again.");
      }
    };

    void handleCallback();

    return () => {
      if (bootTimer) clearTimeout(bootTimer);
    };
  }, [navigate]);

  if (authenticated) {
    return <TerminalBoot />;
  }

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        minHeight: "100vh",
        fontFamily: "'Share Tech Mono', monospace",
        background: "#1a1a2e",
        color: "#33ff33",
        padding: "2rem",
      }}
    >
      <div style={{ maxWidth: "420px", textAlign: "center" }}>
        <h1 style={{ fontFamily: "'VT323', monospace", fontSize: "2rem", marginBottom: "1.5rem" }}>
          &gt; BYTESCAPE
        </h1>

        {error ? (
          <>
            <div
              style={{
                background: "#2a1a1a",
                border: "1px solid #ff3333",
                borderRadius: "4px",
                padding: "1rem",
                marginBottom: "1.5rem",
                color: "#ff6666",
              }}
            >
              ⚠ {error}
            </div>
            <a
              href="/login"
              style={{
                color: "#33ff33",
                textDecoration: "none",
                fontSize: "0.9rem",
              }}
            >
              &gt; return to sign in
            </a>
          </>
        ) : (
          <>
            <div style={{ marginBottom: "1rem", opacity: 0.7 }}>{status}</div>
            <div
              style={{
                width: "24px",
                height: "24px",
                border: "3px solid #33ff3340",
                borderTopColor: "#33ff33",
                borderRadius: "50%",
                animation: "spin 0.8s linear infinite",
                margin: "0 auto",
              }}
            />
            <style>{`@keyframes spin { to { transform: rotate(360deg); } }`}</style>
          </>
        )}
      </div>
    </div>
  );
}
