import { useState } from 'react';
import { SidebarItem } from '../types';
import { BsHouseFill, BsSearch, BsPersonFill, BsChatDotsFill, BsPeopleFill, BsBoxArrowInDown, BsFolderFill, BsGearFill, BsListUl, BsRss } from 'react-icons/bs';
import { RelayStatusBadge } from './RelayStatusBadge';

/**
 * ═══════════════════════════════════════════════════════════════════════════════
 * PURPOSE
 * ═══════════════════════════════════════════════════════════════════════════════
 * Renders primary app navigation across desktop and mobile form factors,
 * including a hamburger-driven mobile menu and optional feed-tab slot content.
 *
 * HOW IT WORKS
 * - Receives current route-like selection via `activeSidebar` from parent state.
 * - Emits navigation intent through `onNavigate(item)` callback.
 * - Uses local UI state (`menuOpen`) only for mobile dropdown visibility.
 * - Shows `RelayStatusBadge` in desktop footer for network/relay visibility.
 *
 * RELATED FILES
 * - src/App.tsx (owns selected sidebar state and handlers)
 * - src/types/index.ts (`SidebarItem` union type)
 * - src/components/RelayStatusBadge.tsx (relay/network status presentation)
 *
 * CROSS-SYSTEM NOTES
 * - Navigation state is parent/store-orchestrated; this component is presentational.
 * - No direct Tauri `invoke()` usage here; backend connectivity signal is delegated
 *   to `RelayStatusBadge` internals.
 */

interface SidebarProps {
    activeSidebar: SidebarItem;
    onNavigate: (item: SidebarItem) => void;
    /** Optional: feed tab buttons rendered inside the top bar on mobile */
    feedTabSlot?: React.ReactNode;
}

/* All nav items — shown in hamburger menu on mobile */
const ALL_NAV_ITEMS: { id: SidebarItem; icon: React.ReactNode; label: string }[] = [
    { id: 'feed', icon: <BsHouseFill />, label: 'Feed' },
    { id: 'forums', icon: <BsListUl />, label: 'Forums' },
    { id: 'subscriptions', icon: <BsRss />, label: 'Subscriptions' },
    { id: 'chat', icon: <BsChatDotsFill />, label: 'Chat' },
    { id: 'vault', icon: <BsFolderFill />, label: 'Vault' },
    { id: 'search', icon: <BsSearch />, label: 'Search' },
    { id: 'profile', icon: <BsPersonFill />, label: 'Profile' },
    { id: 'social', icon: <BsPeopleFill />, label: 'Social' },
    { id: 'import', icon: <BsBoxArrowInDown />, label: 'Import' },
    { id: 'settings', icon: <BsGearFill />, label: 'Settings' },
];

/**
 * Main navigation shell for desktop sidebar and mobile top-bar/menu variants.
 */
export function Sidebar({ activeSidebar, onNavigate, feedTabSlot }: SidebarProps) {
    const [menuOpen, setMenuOpen] = useState(false);

    // ═══ Mobile interaction helper: navigate and collapse dropdown ═══
    const handleMenuNavigate = (id: SidebarItem) => {
        setMenuOpen(false);
        onNavigate(id);
    };

    return (
        <nav className="sidebar">
            {/* ═══ Desktop layout — full sidebar (hidden on mobile via CSS) ═══ */}
            <div className="sidebar-top">
                <div className="sidebar-logo">BYTESCAPE</div>
                <SidebarIcon id="feed" icon={<BsHouseFill />} label="Feed" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="forums" icon={<BsListUl />} label="Forums" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="subscriptions" icon={<BsRss />} label="Subscriptions" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="search" icon={<BsSearch />} label="Search" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="profile" icon={<BsPersonFill />} label="Profile" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="chat" icon={<BsChatDotsFill />} label="Chat" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="social" icon={<BsPeopleFill />} label="Social" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="import" icon={<BsBoxArrowInDown />} label="Import" active={activeSidebar} onClick={onNavigate} />
                <SidebarIcon id="vault" icon={<BsFolderFill />} label="Vault" active={activeSidebar} onClick={onNavigate} />
            </div>
            <div className="sidebar-bottom">
                <SidebarIcon id="settings" icon={<BsGearFill />} label="Settings" active={activeSidebar} onClick={onNavigate} />
                <RelayStatusBadge />
            </div>

            {/* ═══ Mobile top bar: hamburger + feed tabs (hidden on desktop via CSS) ═══ */}
            <div className="mobile-top-bar">
                <button
                    className={`mobile-hamburger ${menuOpen ? 'open' : ''}`}
                    onClick={() => setMenuOpen(v => !v)}
                    title="Menu"
                >
                    {menuOpen ? '✕' : '☰'}
                </button>
                {/* Feed tabs slot — injected by parent screen when context requires it */}
                {feedTabSlot && (
                    <div className="mobile-feed-tabs">
                        {feedTabSlot}
                    </div>
                )}
                {!feedTabSlot && (
                    <div className="mobile-screen-title">
                        {ALL_NAV_ITEMS.find(t => t.id === activeSidebar)?.label || 'Bytescape'}
                    </div>
                )}
            </div>

            {/* ═══ Dropdown menu (mobile only) ═══ */}
            {menuOpen && (
                <div className="mobile-menu-backdrop" onClick={() => setMenuOpen(false)}>
                    <div className="mobile-menu-dropdown" onClick={e => e.stopPropagation()}>
                        {ALL_NAV_ITEMS.map(t => (
                            <button
                                key={t.id}
                                className={`mobile-menu-item ${activeSidebar === t.id ? 'active' : ''}`}
                                onClick={() => handleMenuNavigate(t.id)}
                            >
                                <span className="mobile-menu-icon">{t.icon}</span>
                                <span className="mobile-menu-label">{t.label}</span>
                            </button>
                        ))}
                    </div>
                </div>
            )}
        </nav>
    );
}

interface SidebarIconProps {
    id: SidebarItem;
    icon: React.ReactNode;
    label: string;
    active: SidebarItem;
    onClick: (id: SidebarItem) => void;
}

/**
 * Small presentational nav button used by desktop sidebar entries.
 */
function SidebarIcon({ id, icon, label, active, onClick }: SidebarIconProps) {
    return (
        <button
            className={`sidebar-icon ${active === id ? "active" : ""}`}
            onClick={() => onClick(id)}
            title={label}
        >
            <span className="sidebar-icon-emoji">{icon}</span>
            <span className="sidebar-icon-label">{label}</span>
        </button>
    );
}
