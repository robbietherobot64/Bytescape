import { useEffect, useState, type ReactNode } from "react";
import { BrowserRouter, Routes, Route, Navigate } from "react-router-dom";
import { Login } from "./pages/Login";
import { OAuthCallback } from "./pages/OAuthCallback";
import { getCurrentUser, refreshSession, storeTokens, clearTokens, type AuthUser } from "./lib/api";
import { FeedScreen } from "./screens/FeedScreen";
import "./styles.css";

/**
 * Session bootstrap: validates stored token at app start.
 * Decides whether to show login or the app shell.
 */
function SessionBootstrap({ children }: { children: (user: AuthUser) => ReactNode }) {
  const [user, setUser] = useState<AuthUser | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const accessToken = localStorage.getItem("bytescape_access_token");
    const refreshToken = localStorage.getItem("bytescape_refresh_token");

    if (!accessToken) {
      setLoading(false);
      return;
    }

    getCurrentUser(accessToken)
      .then((u) => { setUser(u); setLoading(false); })
      .catch(() => {
        // Access token expired — try refresh
        if (refreshToken) {
          refreshSession(refreshToken)
            .then((resp) => {
              storeTokens(resp.access_token, resp.refresh_token);
              setUser(resp.user);
            })
            .catch(() => clearTokens())
            .finally(() => setLoading(false));
        } else {
          clearTokens();
          setLoading(false);
        }
      });
  }, []);

  if (loading) {
    return (
      <div style={{
        display: "flex", alignItems: "center", justifyContent: "center",
        minHeight: "100vh", background: "#1a1a2e", color: "#33ff33",
        fontFamily: "'Share Tech Mono', monospace",
      }}>
        &gt; booting bytescape kernel…
      </div>
    );
  }

  if (!user) return <Navigate to="/login" replace />;
  return <>{children(user)}</>;
}

/**
 * Placeholder app shell for authenticated users.
 */
function AppShell({ user }: { user: AuthUser }) {
  return (
    <div style={{
      minHeight: "100vh", background: "#1a1a2e", color: "#33ff33",
      fontFamily: "'Share Tech Mono', monospace", padding: "2rem",
    }}>
      <header style={{
        display: "flex", justifyContent: "space-between", alignItems: "center",
        marginBottom: "2rem", borderBottom: "1px solid #33ff3330", paddingBottom: "1rem",
      }}>
        <h1 style={{ fontFamily: "'VT323', monospace", fontSize: "1.5rem", letterSpacing: "0.1em" }}>
          BYTESCAPE
        </h1>
        <div style={{ display: "flex", alignItems: "center", gap: "1rem" }}>
          <span style={{ opacity: 0.7 }}>@{user.username}</span>
          <button
            onClick={() => { clearTokens(); window.location.href = "/login"; }}
            style={{
              background: "transparent", border: "1px solid #33ff3340", borderRadius: "4px",
              color: "#33ff33aa", padding: "0.4rem 0.8rem", cursor: "pointer",
              fontFamily: "'Share Tech Mono', monospace", fontSize: "0.8rem",
            }}
          >
            sign out
          </button>
        </div>
      </header>
      <main>
        <p style={{ opacity: 0.6 }}>
          &gt; Welcome, {user.display_name || user.username}.
          {user.did && <><br />&gt; DID: {user.did}</>}
          <br />&gt; Feed coming soon.
        </p>
      </main>
    </div>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <Routes>
        <Route path="/login" element={<Login />} />
        <Route path="/oauth/callback" element={<OAuthCallback />} />
        <Route
          path="/@:handle"
          element={
            <SessionBootstrap>
              {(user) => <AppShell user={user} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/"
          element={
            <SessionBootstrap>
              {(user) => <FeedScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </BrowserRouter>
  );
}
