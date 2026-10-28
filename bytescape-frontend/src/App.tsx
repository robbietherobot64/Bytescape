import React, { useEffect, useState, Suspense } from 'react';
import LoginFlow from './screens/LoginFlow';
import FeedScreen from './screens/FeedScreen';
import { api, refreshAccessToken } from './utils/api';
import { chatApi } from './utils/apiChat';
import SidebarNav from './components/SidebarNav';
import ChatDock from './components/ChatDock';
import type { TabName } from './components/tabs';
import MobileNav from './components/MobileNav';

const EventsLayout = React.lazy(() => import('./components/EventsLayout'));
const AccountsScreen = React.lazy(() => import('./screens/AccountsScreen'));
const ProfileScreen = React.lazy(() => import('./screens/ProfileScreen'));
const NotificationsScreen = React.lazy(() => import('./screens/NotificationsScreen'));
const VaultScreen = React.lazy(() => import('./screens/VaultScreen'));
const ForumsScreen = React.lazy(() => import('./screens/ForumsScreen'));
const ExchangeScreen = React.lazy(() => import('./screens/ExchangeScreen'));
const FollowingScreen = React.lazy(() => import('./screens/FollowingScreen'));

function LoadingSpinner() {
  return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 40 }}>
      <div style={{ color: 'var(--text-muted)', fontSize: 14 }}>Loading...</div>
    </div>
  );
}

type AppPhase = 'login' | 'app' | 'checking';

class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { error: Error | null }> {
  constructor(props: any) { super(props); this.state = { error: null }; }
  static getDerivedStateFromError(error: Error) { return { error }; }
  render() {
    if (this.state.error) return (
      <div style={{ padding: 20, color: '#ff3333', background: '#111', height: '100%', fontFamily: 'monospace' }}>
        <h2>Component Crash</h2>
        <pre>{this.state.error.stack || this.state.error.message}</pre>
      </div>
    );
    return this.props.children;
  }
}

const LOCALHOST_MODE = import.meta.env.VITE_LOCALHOST_MODE === 'true';

function getInitialPhase(): AppPhase {
  const token = localStorage.getItem('bytescape_token');
  if (token) return 'app';
  const refresh = localStorage.getItem('bytescape_refresh_token');
  if (refresh) return 'checking';
  return 'login';
}

export default function App() {
  const [phase, setPhase] = React.useState<AppPhase>(getInitialPhase);
  const [openTabs, setOpenTabs] = React.useState<TabName[]>(['Feed']);
  const [activeTab, setActiveTab] = React.useState<TabName>('Feed');
  const [notification, setNotification] = useState<string | null>(null);
  const [toast, setToast] = useState<{ message: string; type: string } | null>(null);
  const [notifCount, setNotifCount] = useState(0);
  const [msgCount, setMsgCount] = useState(0);
  const [viewedProfile, setViewedProfile] = useState<string | null>(null);
  const [mobileMoreOpen, setMobileMoreOpen] = useState(false);

  // On mount: if no token but refresh token exists, try to auto-refresh
  useEffect(() => {
    if (phase === 'checking') {
      refreshAccessToken().then((newToken) => {
        if (newToken) {
          setPhase('app');
        } else {
          setPhase('login');
        }
      });
    }
  }, []);

  // On mount: check for redirect flags set by Welcome/first-session screen
  useEffect(() => {
    if (phase === 'app') {
      const redirectTab = localStorage.getItem('bytescape_redirect_tab');
      if (redirectTab) {
        localStorage.removeItem('bytescape_redirect_tab');
        if (!openTabs.includes(redirectTab as TabName)) {
          setOpenTabs(prev => [...prev, redirectTab as TabName]);
        }
        setActiveTab(redirectTab as TabName);
      } else {
        // New user onboarding: route to Profile tab so the tour starts there
        const onboarding = localStorage.getItem('onboarding_complete');
        // Route to Profile at most once per browser session — without this
        // guard every reload snapped the user back to Profile forever.
        if (onboarding === 'false' && !sessionStorage.getItem('onboarding_route_done')) {
          sessionStorage.setItem('onboarding_route_done', '1');
          // Don't set onboarding_complete to 'true' here — let the tour handle that
          if (!openTabs.includes('Profile')) {
            setOpenTabs(prev => [...prev, 'Profile']);
          }
          setActiveTab('Profile');
        }
      }
    }
  }, [phase]);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const provider = params.get('provider');
    const success = params.get('success');
    const error = params.get('error');
    if (provider && success === 'true') {
      window.history.replaceState({}, '', '/app');
      const pName = provider.charAt(0).toUpperCase() + provider.slice(1);
      setNotification(`${pName} account linked successfully!`);
      if (!openTabs.includes('Accounts')) {
        setOpenTabs(prev => [...prev, 'Accounts']);
      }
      setActiveTab('Accounts');
      setTimeout(() => setNotification(null), 5000);
    } else if (provider && success === 'false' && error) {
      window.history.replaceState({}, '', '/app');
      const pName = provider.charAt(0).toUpperCase() + provider.slice(1);
      setNotification(`${pName} linking failed: ${error}`);
      if (!openTabs.includes('Accounts')) {
        setOpenTabs(prev => [...prev, 'Accounts']);
      }
      setActiveTab('Accounts');
      setTimeout(() => setNotification(null), 8000);
    }
  }, []);

  // Sidebar badges: notification + message unread counts.
  useEffect(() => {
    let alive = true;
    const poll = () => {
      api<{ count?: number }>('/api/notifications/unread-count')
        .then((r) => {
          if (alive) setNotifCount(r.count || 0);
        })
        .catch(() => {});
      chatApi
        .conversations()
        .then((cs) => {
          if (alive) setMsgCount(cs.reduce((s, c) => s + (c.unread_count || 0), 0));
        })
        .catch(() => {});
    };
    poll();
    const interval = setInterval(poll, 60000);
    window.addEventListener('bytescape:notificationsChanged', poll);
    return () => {
      alive = false;
      clearInterval(interval);
      window.removeEventListener('bytescape:notificationsChanged', poll);
    };
  }, []);

  useEffect(() => {
    const handler = () => {
      const provider = localStorage.getItem('last_linked_provider') || 'Account';
      setNotification(`${provider} linked successfully!`);
      setTimeout(() => setNotification(null), 5000);
    };
    window.addEventListener('bytescape:accountLinked', handler);
    return () => window.removeEventListener('bytescape:accountLinked', handler);
  }, []);

  useEffect(() => {
    const handler = () => setViewedProfile(null);
    window.addEventListener('bytescape:viewOwnProfile', handler);
    return () => window.removeEventListener('bytescape:viewOwnProfile', handler);
  }, []);

  // Interaction-failure toasts must work on every tab — this listener lives
  // on the always-mounted App root (it was FeedLayout-only, which unmounts
  // away from the Feed tab and silently dropped the errors).
  useEffect(() => {
    const handler = (e: Event) => {
      const detail = (e as CustomEvent).detail;
      setToast(detail);
      setTimeout(() => setToast(null), 3000);
    };
    window.addEventListener('bytescape:toast', handler);
    return () => window.removeEventListener('bytescape:toast', handler);
  }, []);

  // Handle tour navigation to feed
  useEffect(() => {
    const handler = () => {
      if (!openTabs.includes('Feed')) {
        setOpenTabs(prev => [...prev, 'Feed']);
      }
      setActiveTab('Feed');
    };
    window.addEventListener('bytescape:navigateToFeed', handler);
    return () => window.removeEventListener('bytescape:navigateToFeed', handler);
  }, [openTabs]);

  const openTab = React.useCallback((tab: TabName) => {
    setOpenTabs(prev => prev.includes(tab) ? prev : [...prev, tab]);
    setActiveTab(tab);
    if (tab === 'Profile') setViewedProfile(null);
  }, []);

  const selectTab = React.useCallback((tab: TabName) => {
    setActiveTab(tab);
    if (!openTabs.includes(tab)) {
      setOpenTabs(prev => [...prev, tab]);
    }
  }, [openTabs]);

  const openChat = React.useCallback(() => {
    window.dispatchEvent(new Event('bytescape:openChatPanel'));
  }, []);

  const handleInterests = React.useCallback(() => {
    if (!openTabs.includes('Feed')) openTab('Feed');
    setActiveTab('Feed');
    window.dispatchEvent(new Event('bytescape:openInterests'));
  }, [openTabs, openTab]);

  const handleLogout = React.useCallback(async () => {
    const { disposeMatrixClient } = await import('./utils/matrix');
    disposeMatrixClient();
    localStorage.clear();
    window.location.reload();
  }, []);

  useEffect(() => {
    const handler = (e: Event) => {
      const { handle, source } = (e as CustomEvent).detail;
      const cleanHandle = (handle || '').replace(/^@+/, '').trim();
      if (!cleanHandle) return;
      const parts = cleanHandle.split('@').filter(Boolean);
      if (parts.length >= 2) {
        const username = parts[0];
        const domain = parts[parts.length - 1];
        window.open(`https://${domain}/@${username}`, '_blank');
      } else {
        setViewedProfile(cleanHandle);
        setOpenTabs(prev => prev.includes('Profile') ? prev : [...prev, 'Profile']);
        setActiveTab('Profile');
      }
    };
    window.addEventListener('bytescape:viewProfile', handler);
    return () => window.removeEventListener('bytescape:viewProfile', handler);
  }, []);

  if (phase === 'login') {
    return (
      <ErrorBoundary>
        <LoginFlow onComplete={() => setPhase('app')} />
      </ErrorBoundary>
    );
  }

  if (phase === 'checking') {
    return (
      <div className="fullscreen" style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', flexDirection: 'column' }}>
        <div className="terminal-title" style={{ marginBottom: 16 }}>RESTORING SESSION</div>
        <div style={{ color: 'var(--text-muted)', fontSize: 14 }}>Checking credentials...</div>
      </div>
    );
  }

  return (
    <div className="app">
      {notification && (
        <div className="notification" style={{
          position: 'fixed', top: 60, left: '50%', transform: 'translateX(-50%)',
          background: '#2d5a2d', color: '#fff', padding: '8px 16px', borderRadius: 8,
          zIndex: 1000, fontSize: 14,
        }}>
          {notification}
        </div>
      )}
      {toast && (
        <div className={`toast toast-${toast.type}`}>
          {toast.message}
        </div>
      )}
      <SidebarNav
        activeTab={activeTab}
        onNavigate={selectTab}
        onOpenChat={openChat}
        onLogout={handleLogout}
        onInterests={handleInterests}
        notifCount={notifCount}
        msgCount={msgCount}
      />
      <ChatDock />
      <div className="tab-content">
        <Suspense fallback={<LoadingSpinner />}>
          {activeTab === 'Feed' && (
            <FeedScreen
              onExpandChat={openChat}
              onNavigate={(t) => { if (!openTabs.includes(t as TabName)) openTab(t as TabName); selectTab(t as TabName); }}
              onLogout={handleLogout}
              onInterests={handleInterests}
              activeTab={activeTab}
            />
          )}
          {activeTab === 'Accounts' && <AccountsScreen />}
          {activeTab === 'Profile' && (
            viewedProfile
              ? <ProfileScreen username={viewedProfile} onViewProfile={setViewedProfile} />
              : <ProfileScreen onViewProfile={setViewedProfile} />
          )}
          {activeTab === 'Forums' && <ForumsScreen />}
          {activeTab === 'Exchange' && <ExchangeScreen />}
          {activeTab === 'Events' && <EventsLayout />}
          {activeTab === 'Vault' && <VaultScreen />}
          {activeTab === 'Notifications' && <NotificationsScreen />}
          {activeTab === 'Following' && <FollowingScreen />}
        </Suspense>
      </div>
      {/* Mobile bottom nav */}
      <MobileNav
        activeTab={activeTab}
        onSelectTab={(t) => { if (!openTabs.includes(t)) openTab(t); selectTab(t); }}
        onOpenMore={() => setMobileMoreOpen(true)}
      />
      {/* Mobile more sheet — slides in from right */}
      {mobileMoreOpen && (
        <>
          <div className="mobile-more-overlay" onClick={() => setMobileMoreOpen(false)} />
          <div className="mobile-more-sheet">
            <div className="mobile-more-header">
              <span>More</span>
              <button onClick={() => setMobileMoreOpen(false)}>✕</button>
            </div>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Forums')) openTab('Forums'); selectTab('Forums'); setMobileMoreOpen(false); }}>
              💬 Forums
            </button>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Exchange')) openTab('Exchange'); selectTab('Exchange'); setMobileMoreOpen(false); }}>
              🔁 Exchange
            </button>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Events')) openTab('Events'); selectTab('Events'); setMobileMoreOpen(false); }}>
              📅 Events
            </button>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Vault')) openTab('Vault'); selectTab('Vault'); setMobileMoreOpen(false); }}>
              🖼️ Vault
            </button>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Following')) openTab('Following'); selectTab('Following'); setMobileMoreOpen(false); }}>
              👥 Following
            </button>
            <button className="mobile-more-item" onClick={() => { if (!openTabs.includes('Accounts')) openTab('Accounts'); selectTab('Accounts'); setMobileMoreOpen(false); }}>
              🔗 Accounts
            </button>
            <button className="mobile-more-item" onClick={() => { handleInterests?.(); setMobileMoreOpen(false); }}>
              ⭐ Interests
            </button>
            <button className="mobile-more-item logout" onClick={() => { handleLogout?.(); setMobileMoreOpen(false); }}>
              🚪 Logout
            </button>
          </div>
        </>
      )}
    </div>
  );
}
