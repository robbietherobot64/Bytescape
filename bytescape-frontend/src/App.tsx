import React, { useEffect, useState } from 'react';
import LoginFlow from './screens/LoginFlow';
import FeedScreen from './screens/FeedScreen';
import EventsLayout from './components/EventsLayout';
import AccountsScreen from './screens/AccountsScreen';
import ProfileScreen from './screens/ProfileScreen';
import ChatScreen from './screens/ChatScreen';
import { disposeMatrixClient } from './utils/matrix';
import TabBar, { TabName } from './components/TabBar';

type AppPhase = 'login' | 'app';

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

export default function App() {
  const [phase, setPhase] = React.useState<AppPhase>(
    localStorage.getItem('bytescape_token') ? 'app' : 'login'
  );
  const [openTabs, setOpenTabs] = React.useState<TabName[]>(['Feed']);
  const [activeTab, setActiveTab] = React.useState<TabName>('Feed');
  const [notification, setNotification] = useState<string | null>(null);
  const [viewedProfile, setViewedProfile] = useState<string | null>(null);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const provider = params.get('provider');
    const success = params.get('success');
    const error = params.get('error');
    if (provider && success === 'true') {
      window.history.replaceState({}, '', '/');
      const pName = provider.charAt(0).toUpperCase() + provider.slice(1);
      setNotification(`${pName} account linked successfully!`);
      if (!openTabs.includes('Accounts')) {
        setOpenTabs(prev => [...prev, 'Accounts']);
      }
      setActiveTab('Accounts');
      setTimeout(() => setNotification(null), 5000);
    } else if (provider && success === 'false' && error) {
      window.history.replaceState({}, '', '/');
      const pName = provider.charAt(0).toUpperCase() + provider.slice(1);
      setNotification(`${pName} linking failed: ${error}`);
      if (!openTabs.includes('Accounts')) {
        setOpenTabs(prev => [...prev, 'Accounts']);
      }
      setActiveTab('Accounts');
      setTimeout(() => setNotification(null), 8000);
    }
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

  const openTab = React.useCallback((tab: TabName) => {
    setOpenTabs(prev => prev.includes(tab) ? prev : [...prev, tab]);
    setActiveTab(tab);
    if (tab === 'Profile') setViewedProfile(null);
  }, []);

  const closeTab = React.useCallback((tab: TabName) => {
    setOpenTabs(prev => {
      const next = prev.filter(t => t !== tab);
      if (next.length === 0) next.push('Feed');
      if (activeTab === tab) setActiveTab(next[next.length - 1]);
      return next;
    });
  }, [activeTab]);

  const selectTab = React.useCallback((tab: TabName) => {
    setActiveTab(tab);
    if (!openTabs.includes(tab)) {
      setOpenTabs(prev => [...prev, tab]);
    }
  }, [openTabs]);

  const expandChat = React.useCallback(() => {
    openTab('Chat');
  }, [openTab]);

  const handleInterests = React.useCallback(() => {
    if (!openTabs.includes('Feed')) openTab('Feed');
    setActiveTab('Feed');
    window.dispatchEvent(new Event('bytescape:openInterests'));
  }, [openTabs, openTab]);

  const handleLogout = React.useCallback(() => {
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
      <TabBar
        openTabs={openTabs}
        activeTab={activeTab}
        onSelectTab={selectTab}
        onCloseTab={closeTab}
        onOpenTab={openTab}
        onLogout={handleLogout}
        onInterests={handleInterests}
        viewedProfile={viewedProfile}
      />
      <div className="tab-content">
        {activeTab === 'Feed' && <FeedScreen onExpandChat={expandChat} />}
        {activeTab === 'Accounts' && <AccountsScreen />}
        {activeTab === 'Profile' && (
          viewedProfile
            ? <ProfileScreen username={viewedProfile} onViewProfile={setViewedProfile} />
            : <ProfileScreen onViewProfile={setViewedProfile} />
        )}
        {activeTab === 'Forums' && <div className="placeholder-screen"><div className="emoji">💬</div><h2>Forums</h2><p>Federated forums coming soon.</p></div>}
        {activeTab === 'Exchange' && <div className="placeholder-screen"><div className="emoji">🔁</div><h2>Exchange</h2><p>Federated marketplace coming soon.</p></div>}
        {activeTab === 'Events' && <EventsLayout />}
        {activeTab === 'Chat' && <ChatScreen onClose={() => closeTab('Chat')} />}
      </div>
    </div>
  );
}
