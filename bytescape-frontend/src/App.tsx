import { useEffect, useState, type ReactNode } from "react";
import { BrowserRouter, Routes, Route, Navigate, useParams } from "react-router-dom";
import { Login } from "./pages/Login";
import { Signup } from "./pages/Signup";
import { OAuthCallback } from "./pages/OAuthCallback";
import { ResetPassword } from "./pages/ResetPassword";
import { getCurrentUser, refreshSession, storeTokens, clearTokens, type AuthUser } from "./lib/api";
import { FeedScreen } from "./screens/FeedScreen";
import { ProfileScreen } from "./screens/ProfileScreen";
import { ImportScreen } from "./screens/ImportScreen";
import { VaultScreen } from "./screens/VaultScreen";
import { SocialGraphScreen } from "./screens/SocialGraphScreen";
import { OnboardingTour, isTourComplete } from "./components/onboarding/OnboardingTour";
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
 * OwnProfileGate — renders the profile screen; mounts the onboarding tour
 * only on the owner's own profile (spec 5.5: "Owner with tour not complete").
 */
function OwnProfileGate({ user }: { user: AuthUser }) {
  const { handle = "" } = useParams<{ handle: string }>();
  const isOwn = handle.replace(/^@/, "").toLowerCase() === user.username.toLowerCase();
  return (
    <>
      <ProfileScreen viewerHandle={user.username} />
      {isOwn && !isTourComplete() && <OnboardingTour enabled onComplete={() => {}} />}
    </>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <Routes>
        <Route path="/login" element={<Login />} />
        <Route path="/signup" element={<Signup />} />
        <Route path="/reset-password" element={<ResetPassword />} />
        <Route path="/oauth/callback" element={<OAuthCallback />} />
        <Route
          path="/@:handle"
          element={
            <SessionBootstrap>
              {(user) => (
                <OwnProfileGate user={user} />
              )}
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
        <Route
          path="/import"
          element={
            <SessionBootstrap>
              {(user) => <ImportScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/vault"
          element={
            <SessionBootstrap>
              {(user) => <VaultScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/social-graph"
          element={
            <SessionBootstrap>
              {(user) => <SocialGraphScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </BrowserRouter>
  );
}
