import { useState } from 'react';
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { AuthStatus } from '../types';
import { ThemePicker } from '../components/ThemePicker';
import { IdentitySection } from '../components/settings/IdentitySection';
import { SubscriptionList } from '../components/settings/SubscriptionList';
import { AddSubscription } from '../components/settings/AddSubscription';
import { ConnectedAccounts } from '../components/settings/ConnectedAccounts';
import { ImportHistory } from '../components/settings/ImportHistory';
import { MigratePlatform } from '../components/settings/MigratePlatform';

/**
 * PURPOSE
 * - Centralize identity, subscriptions, appearance, sync, and data-management
 *   operations in one settings surface using the identity-first architecture.
 *
 * HOW IT WORKS
 * - Identity section shows current AP actor and web_did.
 * - Subscriptions section manages fediverse/RSS subscriptions.
 * - Write accounts section shows linked accounts with posting credentials.
 * - Import history shows archived platform identities.
 * - Migration wizard imports posts and converts follows to subscriptions.
 *
 * RELATED FILES
 * - src/components/settings/IdentitySection.tsx
 * - src/components/settings/SubscriptionList.tsx
 * - src/components/settings/AddSubscription.tsx
 * - src/components/settings/WriteAccounts.tsx
 * - src/components/settings/ImportHistory.tsx
 * - src/components/settings/MigratePlatform.tsx
 * - src/store/subscription.ts
 * - src-tauri/src/lib.rs (settings/auth/sync/export commands + events)
 */

interface SettingsScreenProps {
    auth: AuthStatus | null;
    archiveCount: number;
    onLogout: () => void;
    onClearVault?: () => void;
    onAuthUpdated?: (auth: AuthStatus) => void;
}

/**
 * Settings screen component — identity-first architecture (v29).
 */
export function SettingsScreen({ auth, archiveCount, onLogout, onAuthUpdated }: SettingsScreenProps) {
    const [error, setError] = useState("");
    const [status, setStatus] = useState("");
    const [isExporting, setIsExporting] = useState(false);
    const [exportStatus, setExportStatus] = useState<string | null>(null);
    const [loadingSync, setLoadingSync] = useState(false);
    const [createdTicket, setCreatedTicket] = useState<string | null>(null);
    const [joinTicket, setJoinTicket] = useState("");
    const [syncStatus, setSyncStatus] = useState("");
    const [showMigration, setShowMigration] = useState(false);

    async function createSyncDoc() {
        setLoadingSync(true);
        setSyncStatus("");
        try {
            const result = await invoke<{ ticket: string, namespace_id: string }>("create_sync_doc");
            setCreatedTicket(result.ticket);
            setSyncStatus(`Created new group ID: ${result.namespace_id.slice(0, 8)}...`);
        } catch (e: any) {
            console.error("Failed to create sync doc:", e);
            setSyncStatus("Error creating sync group: " + (typeof e === "string" ? e : JSON.stringify(e)));
        } finally {
            setLoadingSync(false);
        }
    }

    async function joinSyncDoc() {
        if (!joinTicket) return;
        setLoadingSync(true);
        setSyncStatus("");
        try {
            const namespaceId = await invoke<string>("join_sync_doc", { ticketStr: joinTicket });
            setSyncStatus(`Successfully joined group ID: ${namespaceId.slice(0, 8)}...`);
            setJoinTicket("");
        } catch (e: any) {
            console.error("Failed to join sync doc:", e);
            setSyncStatus("Error joining sync group: " + (typeof e === "string" ? e : JSON.stringify(e)));
        } finally {
            setLoadingSync(false);
        }
    }

    function copyToClipboard(text: string | null) {
        if (text) {
            navigator.clipboard.writeText(text);
            setSyncStatus("Ticket copied to clipboard!");
            setTimeout(() => setSyncStatus(""), 3000);
        }
    }

    async function handleClearVault() {
        if (confirm("⚠️ DELETE ACCOUNT — This will permanently erase ALL your data, linked accounts, identity, and imported content. This cannot be undone. Continue?")) {
            try {
                await invoke("delete_account");
                setStatus("Account deleted. All data wiped.");
                onLogout();
            } catch (e: any) {
                setError(typeof e === "string" ? e : "Failed to delete account");
            }
        }
    }

    async function handleExport() {
        setExportStatus(null);
        try {
            const includeMedia = confirm('Include media files in export? (This will make the file larger but includes all images/videos.)');
            const filePath = await save({
                title: 'Export Vault Data',
                defaultPath: `bytescape-export-${new Date().toISOString().slice(0, 10)}.zip`,
                filters: [{ name: 'ZIP Archive', extensions: ['zip'] }],
            });
            if (!filePath) return;

            setIsExporting(true);
            setExportStatus('Exporting…');

            const result = await invoke<{
                path: string;
                item_count: number;
                contact_count: number;
                message_count: number;
                media_count: number;
                size_bytes: number;
            }>('export_vault_data', {
                outputPath: filePath,
                includeMedia: includeMedia,
            });

            const sizeMb = (result.size_bytes / (1024 * 1024)).toFixed(1);
            setExportStatus(
                `✅ Exported ${result.item_count} items, ${result.contact_count} contacts, ${result.message_count} messages` +
                (includeMedia ? `, ${result.media_count} media files` : '') +
                ` (${sizeMb} MB)`
            );
        } catch (e: any) {
            console.error('Export failed:', e);
            setExportStatus(`❌ Export failed: ${typeof e === 'string' ? e : 'Unknown error'}`);
        } finally {
            setIsExporting(false);
        }
    }

    return (
        <div className="screen-centered" style={{ paddingBottom: 40 } as React.CSSProperties}>
            <div className="main-header">
                <h1>⚙️ Settings</h1>
            </div>

            {/* Identity */}
            <div className="card">
                <IdentitySection auth={auth} onLogout={onLogout} />
            </div>

            {/* Subscriptions */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>📡 Subscriptions</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 4 }}>
                    Follow people, communities, and feeds across the fediverse.
                </p>
                <SubscriptionList />
                <AddSubscription />
            </div>

            {/* Linked Write Accounts */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>🔑 Write Accounts</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 4 }}>
                    Accounts with posting credentials. Reading works without these.
                </p>
                <ConnectedAccounts auth={auth} onAuthUpdated={onAuthUpdated} />
            </div>

            {/* Imported History */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>📦 Imported History</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 4 }}>
                    Previous platform identities migrated into your vault.
                </p>
                {showMigration ? (
                    <MigratePlatform
                        onComplete={() => setShowMigration(false)}
                        onCancel={() => setShowMigration(false)}
                    />
                ) : (
                    <ImportHistory onShowMigration={() => setShowMigration(true)} />
                )}
            </div>

            {/* Appearance / Theme */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>🎨 Appearance</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 12 }}>
                    Choose a visual theme. Changes apply instantly.
                </p>
                <ThemePicker />
            </div>

            {/* Bytescape Social — Phase 4.5 server integration */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>☁️ Bytescape Social</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 12 }}>
                    Host your data on bytescape.social for full data sovereignty.
                </p>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 } as React.CSSProperties}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '10px 14px', background: 'var(--bg-panel)', border: 'var(--border-default)', opacity: 0.6 } as React.CSSProperties}>
                        <span style={{ fontSize: '1.1rem' }}>🔑</span>
                        <div style={{ flex: 1 }}>
                            <strong style={{ fontSize: '0.9rem' }}>PDS Account</strong>
                            <p className="text-xs text-muted" style={{ margin: 0 }}>AT Protocol Personal Data Server</p>
                        </div>
                        <span style={{ fontSize: '0.75rem', padding: '2px 8px', background: 'var(--bg-tertiary)', color: 'var(--text-muted)', border: 'var(--border-default)' } as React.CSSProperties}>Coming soon</span>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '10px 14px', background: 'var(--bg-panel)', border: 'var(--border-default)', opacity: 0.6 } as React.CSSProperties}>
                        <span style={{ fontSize: '1.1rem' }}>🐘</span>
                        <div style={{ flex: 1 }}>
                            <strong style={{ fontSize: '0.9rem' }}>AP Actor</strong>
                            <p className="text-xs text-muted" style={{ margin: 0 }}>ActivityPub federation endpoint</p>
                        </div>
                        <span style={{ fontSize: '0.75rem', padding: '2px 8px', background: 'var(--bg-tertiary)', color: 'var(--text-muted)', border: 'var(--border-default)' } as React.CSSProperties}>Coming soon</span>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '10px 14px', background: 'var(--bg-panel)', border: 'var(--border-default)', opacity: 0.6 } as React.CSSProperties}>
                        <span style={{ fontSize: '1.1rem' }}>📡</span>
                        <div style={{ flex: 1 }}>
                            <strong style={{ fontSize: '0.9rem' }}>Relay</strong>
                            <p className="text-xs text-muted" style={{ margin: 0 }}>Iroh relay for P2P persistence</p>
                        </div>
                        <span style={{ fontSize: '0.75rem', padding: '2px 8px', background: 'var(--bg-tertiary)', color: 'var(--text-muted)', border: 'var(--border-default)' } as React.CSSProperties}>Coming soon</span>
                    </div>
                </div>
                <p className="text-xs text-muted" style={{ marginTop: 10, lineHeight: 1.5 }}>
                    Server hosting is being deployed. Once live, you'll be able to migrate your
                    Bluesky and Mastodon accounts to bytescape.social for full data sovereignty.
                </p>
            </div>

            {/* P2P Sync — simplified */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>🔗 Device Sync</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 12 }}>
                    Sync your vault across devices using peer-to-peer tickets.
                </p>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' } as React.CSSProperties}>
                    <button className="btn btn-primary" onClick={createSyncDoc} disabled={loadingSync} style={{ flex: 1, minWidth: 120 } as React.CSSProperties}>
                        {loadingSync ? 'Working...' : '🎟️ Create Ticket'}
                    </button>
                    <div style={{ display: 'flex', gap: 4, flex: 2, minWidth: 200 } as React.CSSProperties}>
                        <input
                            className="input-field"
                            type="text"
                            placeholder="Paste ticket to join..."
                            value={joinTicket}
                            onChange={e => setJoinTicket(e.target.value)}
                            style={{ flex: 1 } as React.CSSProperties}
                        />
                        <button className="btn btn-primary" onClick={joinSyncDoc} disabled={!joinTicket || loadingSync}>
                            Join
                        </button>
                    </div>
                </div>
                {createdTicket && (
                    <div style={{ marginTop: 10, background: 'var(--bg-toolbar)', padding: 8, fontFamily: 'monospace', fontSize: '0.75rem', wordBreak: 'break-all', cursor: 'pointer', border: 'var(--border-default)' } as React.CSSProperties} onClick={() => copyToClipboard(createdTicket)}>
                        {createdTicket}
                        <span style={{ color: 'var(--accent-green)', marginLeft: 8, fontSize: '0.7rem' } as React.CSSProperties}>📋 click to copy</span>
                    </div>
                )}
                {syncStatus && <p className="text-sm" style={{ marginTop: 8, color: syncStatus.includes('Error') ? 'var(--accent-red)' : 'var(--accent-green)' }}>{syncStatus}</p>}
            </div>

            {/* Data Management */}
            <div className="card" style={{ marginTop: 16 }}>
                <h3>📦 Data Management</h3>
                <p className="text-muted text-sm" style={{ marginBottom: 12 }}>
                    {archiveCount} items in your vault
                </p>
                <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' } as React.CSSProperties}>
                    <button className="btn" onClick={handleExport} disabled={isExporting}>
                        {isExporting ? '⏳ Exporting…' : '📤 Export Data'}
                    </button>
                    <button className="btn btn-danger" onClick={handleClearVault}>
                        🗑️ Delete Account ({archiveCount} items)
                    </button>
                </div>
                {exportStatus && <p className="text-sm" style={{ marginTop: 8, color: exportStatus.startsWith('❌') ? 'var(--accent-red)' : 'var(--accent-green)' }}>{exportStatus}</p>}
                {status && <p className="text-sm" style={{ marginTop: 8, color: 'var(--accent-green)' }}>{status}</p>}
                {error && <p className="text-sm" style={{ marginTop: 8, color: "var(--accent-red)" }}>{error}</p>}
            </div>
        </div>
    );
}
