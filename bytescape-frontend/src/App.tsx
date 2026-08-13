import { useEffect, useState, type ReactNode } from "react";
import { BrowserRouter, Routes, Route, Navigate, useParams, useLocation } from "react-router-dom";
import { Login } from "./pages/Login";
import { Signup } from "./pages/Signup";
import { OAuthCallback } from "./pages/OAuthCallback";
import { ResetPassword } from "./pages/ResetPassword";
import { getCurrentUser, refreshSession, storeTokens, clearTokens, type AuthUser } from "./lib/api";
import { FeedScreen } from "./screens/FeedScreen";
import { ProfileScreen } from "./screens/ProfileScreen";
import { ImportScreen } from "./screens/ImportScreen";
import { VaultScreen } from "./screens/VaultScreen";
import { MediaScreen } from "./screens/MediaScreen";
import { SearchScreen } from "./screens/SearchScreen";
import { SocialGraphScreen } from "./screens/SocialGraphScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { NotificationsScreen } from "./screens/NotificationsScreen";
import { EventsScreen } from "./screens/EventsScreen";
import { ExchangeScreen } from "./screens/ExchangeScreen";
import { GamesScreen } from "./screens/GamesScreen";
import { ChatScreen } from "./screens/ChatScreen";
import { FollowingScreen } from "./screens/FollowingScreen";
import { ForumsScreen } from "./screens/ForumsScreen";
import { AccountsScreen } from "./screens/AccountsScreen";
import { fetchSettings } from "./lib/settings-api";
import { themePreset } from "./components/profile/widgetRegistry";
import { applyThemeClass, applyCustomCss, clearThemeClass, clearCustomCss } from "./lib/theme";
import { OnboardingTour, isTourComplete } from "./components/onboarding/OnboardingTour";
import "./styles.css";

/** Boot screen shown while the session is being validated. */
function BootScreen() {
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

/**
 * useSessionUser — validates the stored token once at app start.
 * Returns the authenticated user, or `null` when there is no session
 * (anonymous public viewing, FR-9).
 */
function useSessionUser(): { user: AuthUser | null; loading: boolean } {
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

  return { user, loading };
}

/**
 * SessionBootstrap — gates authenticated screens. Redirects to /login when
 * there is no session.
 */
function SessionBootstrap({ children }: { children: (user: AuthUser) => ReactNode }) {
  const { user, loading } = useSessionUser();

  if (loading) return <BootScreen />;
  if (!user) return <Navigate to="/login" replace />;
  return <>{children(user)}</>;
}

/**
 * PublicProfileRoute — FR-9 unauthenticated viewing: `/@handle` renders for
 * anyone, with or without a session. Signed-in viewers get their own-profile
 * affordances (server derives `is_own` from the Bearer token); anonymous
 * visitors get the read-only public profile. The onboarding tour mounts only
 * for the authenticated owner whose tour is incomplete.
 */
function PublicProfileRoute() {
  const { handle = "" } = useParams<{ handle: string }>();
  const { user, loading } = useSessionUser();

  if (loading) return <BootScreen />;

  const isOwn = !!user && handle.replace(/^@/, "").toLowerCase() === user.username.toLowerCase();
  return (
    <>
      <ProfileScreen />
      {isOwn && !isTourComplete() && <OnboardingTour enabled onComplete={() => {}} />}
    </>
  );
}

/** Routes that are not the single-segment public profile route. */
const NON_PROFILE_SEGMENTS = new Set([
  "login", "signup", "reset-password", "oauth", "settings",
  "import", "vault", "social-graph", "media", "search", "events", "chat",
  "exchange", "games", "following", "forums", "groups", "accounts",
]);

function isProfileRoute(pathname: string): boolean {
  const seg = pathname.split("/").filter(Boolean);
  if (seg.length === 0) return false;
  // Any non-reserved first segment is a profile route, including sub-pages
  // (`/@handle/blog`, `/@handle/gallery`, `/@handle/link/{id}`).
  return !NON_PROFILE_SEGMENTS.has(seg[0]!);
}

interface AppearanceCache {
  themeId: string | null;
  themeAppWide: boolean;
  customCss: string | null;
}

const APPEARANCE_CACHE_KEY = "bytescape_appearance_cache";

function loadAppearanceCache(): AppearanceCache | null {
  try {
    const raw = localStorage.getItem(APPEARANCE_CACHE_KEY);
    return raw ? (JSON.parse(raw) as AppearanceCache) : null;
  } catch {
    return null;
  }
}

/**
 * ThemeRoot — applies the signed-in user's app-wide appearance (BYTES-54,
 * R-10: theme applies app-wide by default, `users.theme_app_wide` opt-out).
 * Profile routes are skipped: ProfileScreen renders the profile OWNER's theme
 * and custom CSS (visitor's own theme never overrides someone else's profile).
 * Reads from a localStorage cache first (no flash on navigation), refreshes
 * from GET /api/settings, and re-syncs on `bytescape:profileUpdated`.
 */
function ThemeRoot() {
  const location = useLocation();
  const profileRoute = isProfileRoute(location.pathname);
  const [appearance, setAppearance] = useState<AppearanceCache | null>(loadAppearanceCache);

  useEffect(() => {
    if (profileRoute) return;
    if (appearance?.themeAppWide) {
      applyThemeClass(appearance.themeId);
      applyCustomCss(appearance.customCss);
    } else {
      clearThemeClass();
      clearCustomCss();
    }
  }, [profileRoute, appearance]);

  useEffect(() => {
    if (!localStorage.getItem("bytescape_access_token")) return;
    let cancelled = false;
    const sync = () => {
      fetchSettings()
        .then((s) => {
          if (cancelled) return;
          const name = s.theme && typeof s.theme.name === "string" ? s.theme.name : null;
          const next: AppearanceCache = {
            themeId: themePreset(name)?.id ?? null,
            themeAppWide: s.theme_app_wide,
            customCss: s.custom_css ?? null,
          };
          localStorage.setItem(APPEARANCE_CACHE_KEY, JSON.stringify(next));
          setAppearance(next);
        })
        .catch(() => {});
    };
    sync();
    document.addEventListener("bytescape:profileUpdated", sync);
    return () => {
      cancelled = true;
      document.removeEventListener("bytescape:profileUpdated", sync);
    };
  }, []);

  return null;
}

/**
 * EventsDeepLink — `/events/{encodedAtUri}` (spec §3.4 mobile fullscreen
 * detail / §6.1 share links). Decodes the URI from the wildcard segment and
 * opens the detail modal on mount.
 */
function EventsDeepLink({ userHandle, viewerDid }: { userHandle: string; viewerDid?: string | null }) {
  const params = useParams<{ "*": string }>();
  const raw = params["*"] ?? "";
  let uri: string | undefined;
  try {
    uri = decodeURIComponent(raw);
  } catch {
    uri = raw; // already decoded by the router
  }
  return <EventsScreen userHandle={userHandle} viewerDid={viewerDid} initialUri={uri} />;
}

export function App() {
  return (
    <BrowserRouter>
      <ThemeRoot />
      <Routes>
        <Route path="/login" element={<Login />} />
        <Route path="/signup" element={<Signup />} />
        <Route path="/reset-password" element={<ResetPassword />} />
        <Route path="/oauth/callback" element={<OAuthCallback />} />
        {/* Public: profile pages render for unauthenticated visitors (FR-9).
            Route uses `/:handle` because react-router v7.18's matcher rejects
            a literal `@` before a param (`/@:handle` never matches); the
            segment still captures `@handle` and callers strip/normalize it. */}
        <Route path="/:handle" element={<PublicProfileRoute />} />
        {/* Custom nav pages + follow sub-views (FR-9 / FR-11): addressable
            URLs so they deep-link and route correctly. */}
        <Route path="/:handle/followers" element={<PublicProfileRoute />} />
        <Route path="/:handle/following" element={<PublicProfileRoute />} />
        <Route path="/:handle/blog" element={<PublicProfileRoute />} />
        <Route path="/:handle/gallery" element={<PublicProfileRoute />} />
        <Route path="/:handle/link/:pageId" element={<PublicProfileRoute />} />
        <Route
          path="/"
          element={
            <SessionBootstrap>
              {(user) => <FeedScreen userHandle={user.username} viewerDid={user.did ?? undefined} />}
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
          path="/media"
          element={
            <SessionBootstrap>
              {(user) => <MediaScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/events"
          element={
            <SessionBootstrap>
              {(user) => <EventsScreen userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        {/* Deep link: /events/{encodedAtUri} (share button / spec §3.4) */}
        <Route
          path="/events/*"
          element={
            <SessionBootstrap>
              {(user) => <EventsDeepLink userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/exchange"
          element={
            <SessionBootstrap>
              {(user) => <ExchangeScreen userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/games"
          element={
            <SessionBootstrap>
              {(user) => <GamesScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/chat"
          element={
            <SessionBootstrap>
              {(user) => <ChatScreen userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/following"
          element={
            <SessionBootstrap>
              {(user) => <FollowingScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        {/* Groups/Forums (FR-20): `/forums` canonical, `/groups` alias. */}
        <Route
          path="/forums"
          element={
            <SessionBootstrap>
              {(user) => <ForumsScreen userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/groups"
          element={
            <SessionBootstrap>
              {(user) => <ForumsScreen userHandle={user.username} viewerDid={user.did} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/accounts"
          element={
            <SessionBootstrap>
              {(user) => <AccountsScreen userHandle={user.username} />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/search"
          element={
            <SessionBootstrap>
              {(user) => <SearchScreen userHandle={user.username} />}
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
        <Route
          path="/notifications"
          element={
            <SessionBootstrap>
              {() => <NotificationsScreen />}
            </SessionBootstrap>
          }
        />
        <Route
          path="/settings"
          element={
            <SessionBootstrap>
              {() => <SettingsScreen />}
            </SessionBootstrap>
          }
        />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </BrowserRouter>
  );
}
