import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { LinkedAccount, AuthStatus } from '../../types';
import { useFeedCacheStore } from '../../store';
import styles from './ConnectedAccounts.module.css';

interface ConnectedAccountsProps {
    auth: AuthStatus | null;
    onAuthUpdated?: (auth: AuthStatus) => void;
}

type Platform = 'bluesky' | 'mastodon' | 'pixelfed' | 'peertube' | 'piefed' | 'lemmy';

const PLATFORMS: { id: Platform; emoji: string; label: string }[] = [
    { id: 'bluesky', emoji: '🦋', label: 'Bluesky' },
    { id: 'mastodon', emoji: '🐘', label: 'Mastodon' },
    { id: 'pixelfed', emoji: '📷', label: 'Pixelfed' },
    { id: 'peertube', emoji: '📺', label: 'PeerTube' },
    { id: 'piefed', emoji: '🥧', label: 'PieFed' },
    { id: 'lemmy', emoji: '👽', label: 'Lemmy' },
];

const PROTOCOL_PLATFORMS: Platform[] = ['mastodon', 'pixelfed', 'peertube'];
const THREADIVERSE_PLATFORMS: Platform[] = ['piefed', 'lemmy'];

/**
 * Connected Accounts section — lists linked accounts, disconnect, and connect new accounts.
 * Extracted from SettingsScreen.tsx (F28-6).
 */
export function ConnectedAccounts({ auth, onAuthUpdated }: ConnectedAccountsProps) {
    const [linkedAccounts, setLinkedAccounts] = useState<LinkedAccount[]>([]);
    const [showPlatformPicker, setShowPlatformPicker] = useState(false);
    const [selectedPlatform, setSelectedPlatform] = useState<Platform | null>(null);
    const [linkIdentifier, setLinkIdentifier] = useState('');
    const [linkLoading, setLinkLoading] = useState(false);
    const [linkError, setLinkError] = useState('');
    const [blueskyOauthPending, setBlueskyOauthPending] = useState(false);
    const [mastodonInstance, setMastodonInstance] = useState('');
    const [mastodonOauthPending, setMastodonOauthPending] = useState(false);
    const [tviServerUrl, setTviServerUrl] = useState('');
    const [tviUsername, setTviUsername] = useState('');
    const [tviPassword, setTviPassword] = useState('');
    const [tviLinkLoading, setTviLinkLoading] = useState(false);

    const { clearAllCaches } = useFeedCacheStore();

    useEffect(() => {
        loadLinkedAccounts();
    }, [auth]);

    useEffect(() => {
        if (!blueskyOauthPending) return;
        let unlistenComplete: UnlistenFn | undefined;
        let unlistenError: UnlistenFn | undefined;
        const timeoutId = setTimeout(() => {
            setBlueskyOauthPending(false);
            setLinkLoading(false);
            setLinkError('Bluesky OAuth timed out. Please try again.');
            invoke('cancel_bluesky_oauth').catch(() => {});
        }, 5 * 60 * 1000);

        listen<AuthStatus>('oauth-complete', () => {
            setBlueskyOauthPending(false);
            setLinkLoading(false);
            setSelectedPlatform(null);
            setShowPlatformPicker(false);
            setLinkIdentifier('');
            clearTimeout(timeoutId);
            loadLinkedAccounts();
            if (onAuthUpdated) {
                invoke<AuthStatus | null>('check_auth_status').then(status => {
                    if (status) onAuthUpdated(status);
                }).catch(() => {});
            }
        }).then(fn => { unlistenComplete = fn; });

        listen<string>('oauth-error', (event) => {
            setBlueskyOauthPending(false);
            setLinkLoading(false);
            clearTimeout(timeoutId);
            setLinkError(typeof event.payload === 'string' ? event.payload : 'Bluesky OAuth failed');
        }).then(fn => { unlistenError = fn; });

        return () => {
            clearTimeout(timeoutId);
            unlistenComplete?.();
            unlistenError?.();
        };
    }, [blueskyOauthPending, onAuthUpdated]);

    useEffect(() => {
        if (!mastodonOauthPending) return;
        let unlistenComplete: UnlistenFn | undefined;
        let unlistenError: UnlistenFn | undefined;
        const timeoutId = setTimeout(() => {
            setMastodonOauthPending(false);
            setLinkLoading(false);
            setLinkError('Mastodon OAuth timed out. Please try again.');
        }, 5 * 60 * 1000);

        listen<AuthStatus>('mastodon-auth-complete', () => {
            setMastodonOauthPending(false);
            setLinkLoading(false);
            setSelectedPlatform(null);
            setShowPlatformPicker(false);
            setMastodonInstance('');
            clearTimeout(timeoutId);
            loadLinkedAccounts();
            if (onAuthUpdated) {
                invoke<AuthStatus | null>('check_auth_status').then(status => {
                    if (status) onAuthUpdated(status);
                }).catch(() => {});
            }
        }).then(fn => { unlistenComplete = fn; });

        listen<string>('mastodon-auth-error', (event) => {
            setMastodonOauthPending(false);
            setLinkLoading(false);
            clearTimeout(timeoutId);
            setLinkError(typeof event.payload === 'string' ? event.payload : 'Mastodon OAuth failed');
        }).then(fn => { unlistenError = fn; });

        return () => {
            clearTimeout(timeoutId);
            unlistenComplete?.();
            unlistenError?.();
        };
    }, [mastodonOauthPending, onAuthUpdated]);

    async function loadLinkedAccounts() {
        try {
            const accounts = await invoke<LinkedAccount[]>('list_linked_accounts');
            setLinkedAccounts(accounts);
        } catch {
            const fallback: LinkedAccount[] = [];
            if (auth?.source === 'bluesky') {
                fallback.push({
                    protocol: 'bluesky',
                    identifier: auth.did,
                    display_handle: '@' + auth.handle,
                    connected_at: Date.now() / 1000,
                    active: true,
                });
            }
            try {
                const mastodonSession = await invoke<any>('mastodon_get_session');
                if (mastodonSession) {
                    fallback.push({
                        protocol: 'mastodon',
                        identifier: `acct:${mastodonSession.username}@${mastodonSession.instance}`,
                        display_handle: `@${mastodonSession.username}@${mastodonSession.instance}`,
                        connected_at: Date.now() / 1000,
                        active: true,
                    });
                }
            } catch {}
            setLinkedAccounts(fallback);
        }
    }

    async function handleDisconnect(account: LinkedAccount) {
        try {
            try {
                await invoke('unlink_account', { protocol: account.protocol, identifier: account.identifier });
            } catch {
                if (account.protocol === 'mastodon') {
                    await invoke('mastodon_disconnect');
                } else if (account.protocol === 'bluesky') {
                    await invoke('logout_bluesky');
                }
            }
            clearAllCaches();
            await loadLinkedAccounts();
            if (onAuthUpdated) {
                try {
                    const status = await invoke<AuthStatus | null>('check_auth_status');
                    if (status) onAuthUpdated(status);
                } catch {}
            }
        } catch (e: any) {
            alert('Failed to disconnect: ' + e);
        }
    }

    async function handleLinkBluesky() {
        if (!linkIdentifier.trim()) {
            setLinkError('Enter your Bluesky handle (e.g. user.bsky.social)');
            return;
        }
        setLinkLoading(true);
        setLinkError('');
        try {
            const authUrl = await invoke<string>('start_bluesky_oauth', { handle: linkIdentifier.trim() });
            setBlueskyOauthPending(true);
            const { openInApp } = await import('../../utils/openInApp');
            openInApp(authUrl, 'Bluesky Auth');
        } catch (e: any) {
            setLinkLoading(false);
            setLinkError(typeof e === 'string' ? e : e.message || 'Failed to start Bluesky OAuth');
        }
    }

    async function startMastodonAuth() {
        if (!mastodonInstance) return;
        setLinkLoading(true);
        setLinkError('');
        try {
            let instance = mastodonInstance.trim();
            if (instance.startsWith('http://')) instance = instance.slice(7);
            if (instance.startsWith('https://')) instance = instance.slice(8);
            instance = instance.split('/')[0];
            setMastodonInstance(instance);

            const url = await invoke<string>('mastodon_register_app', { instance });
            setMastodonOauthPending(true);
            const { openInApp } = await import('../../utils/openInApp');
            openInApp(url, 'Mastodon Auth');
        } catch (e: any) {
            setLinkLoading(false);
            setLinkError('Failed to start Mastodon auth: ' + e);
        }
    }

    function getProtocolEmoji(protocol: string) {
        switch (protocol) {
            case 'bluesky': return '🦋';
            case 'mastodon': return '🐘';
            case 'lemmy': return '👽';
            case 'mbin': return '📚';
            case 'piefed': return '🥧';
            case 'pixelfed': return '📷';
            case 'peertube': return '📺';
            default: return '🔗';
        }
    }

    async function linkThreadiverseAccount() {
        if (!tviServerUrl.trim() || !tviUsername.trim() || !tviPassword.trim()) {
            setLinkError('Instance URL, username, and password are required');
            return;
        }
        setTviLinkLoading(true);
        setLinkError('');
        try {
            const protocol = selectedPlatform as string;
            await invoke('link_threadiverse_account', {
                protocol,
                serverUrl: tviServerUrl.trim(),
                username: tviUsername.trim(),
                password: tviPassword,
            });
            setSelectedPlatform(null);
            setTviServerUrl('');
            setTviUsername('');
            setTviPassword('');
            await loadLinkedAccounts();
            if (onAuthUpdated) {
                try {
                    const status = await invoke<AuthStatus | null>('check_auth_status');
                    if (status) onAuthUpdated(status);
                } catch {}
            }
        } catch (e: any) {
            setLinkError(typeof e === 'string' ? e : 'Failed to link account: ' + (e.message || e));
        } finally {
            setTviLinkLoading(false);
        }
    }

    function getPlatformLabel(platform: Platform) {
        return platform === 'pixelfed' ? '📷 Link Pixelfed'
            : platform === 'peertube' ? '📺 Link PeerTube'
            : platform === 'mastodon' ? '🐘 Link Mastodon'
            : platform === 'piefed' ? '🥧 Link PieFed'
            : platform === 'lemmy' ? '👽 Link Lemmy'
            : '🦋 Link Bluesky';
    }

    return (
        <div className={styles.linkedAccounts}>
            <div className={styles.sectionLabel}>Linked Accounts</div>

            {linkedAccounts.map(account => (
                <div key={account.identifier} className={styles.accountRow}>
                    <span className={styles.accountEmoji}>{getProtocolEmoji(account.protocol)}</span>
                    <div className={styles.accountInfo}>
                        <strong className={styles.accountHandle}>{account.display_handle}</strong>
                        <p className={styles.accountMeta}>
                            {account.protocol.charAt(0).toUpperCase() + account.protocol.slice(1)} · {account.identifier.startsWith('did:plc:') ? account.identifier.substring(0, 20) + '...' : 'Connected'}
                        </p>
                    </div>
                    <span className={styles.linkedBadge}>✓ Linked</span>
                    <button
                        className={styles.disconnectBtn}
                        onClick={() => handleDisconnect(account)}
                    >
                        Disconnect
                    </button>
                </div>
            ))}

            {!selectedPlatform ? (
                <div className={styles.connectWrapper}>
                    <button
                        className={styles.connectBtn}
                        onClick={() => setShowPlatformPicker(!showPlatformPicker)}
                    >
                        ＋ Connect Account
                    </button>
                    {showPlatformPicker && (
                        <div className={styles.platformPicker}>
                            <div className={styles.pickerHeader}>SELECT PLATFORM</div>
                            {PLATFORMS.map(p => (
                                <button
                                    key={p.id}
                                    className={styles.platformOption}
                                    onClick={() => { setSelectedPlatform(p.id); setShowPlatformPicker(false); setLinkError(''); }}
                                >
                                    <span className={styles.platformEmoji}>{p.emoji}</span>
                                    {p.label}
                                </button>
                            ))}
                        </div>
                    )}
                </div>
            ) : selectedPlatform === 'bluesky' ? (
                <div className={styles.linkForm}>
                    <div className={styles.linkFormHeader}>
                        <strong>🦋 Link Bluesky</strong>
                        <button
                            className={styles.cancelBtn}
                            onClick={() => { setSelectedPlatform(null); setBlueskyOauthPending(false); setLinkLoading(false); setLinkError(''); invoke('cancel_bluesky_oauth').catch(() => {}); }}
                        >
                            Cancel
                        </button>
                    </div>
                    {blueskyOauthPending ? (
                        <div className={styles.oauthPending}>
                            <p>⏳ Waiting for Bluesky authorization...</p>
                            <p className={styles.oauthHint}>Complete the login in your browser. This will update automatically.</p>
                        </div>
                    ) : (
                        <>
                            <input
                                className="input-field"
                                type="text"
                                placeholder="Handle (e.g. user.bsky.social)"
                                value={linkIdentifier}
                                onChange={e => setLinkIdentifier(e.target.value)}
                                onKeyDown={e => e.key === 'Enter' && handleLinkBluesky()}
                            />
                            <button
                                className="btn btn-primary"
                                onClick={handleLinkBluesky}
                                disabled={linkLoading}
                            >
                                {linkLoading ? 'Starting OAuth...' : 'Authorize in Browser'}
                            </button>
                        </>
                    )}
                    {linkError && <p className={styles.errorText}>{linkError}</p>}
                </div>
            ) : PROTOCOL_PLATFORMS.includes(selectedPlatform) ? (
                <div className={styles.linkForm}>
                    <div className={styles.linkFormHeader}>
                        <strong>{getPlatformLabel(selectedPlatform)}</strong>
                        <button
                            className={styles.cancelBtn}
                            onClick={() => { setSelectedPlatform(null); setMastodonOauthPending(false); setLinkLoading(false); setLinkError(''); setMastodonInstance(''); }}
                        >
                            Cancel
                        </button>
                    </div>
                    {mastodonOauthPending ? (
                        <div className={styles.oauthPending}>
                            <p>⏳ Waiting for authorization...</p>
                            <p className={styles.oauthHint}>Complete the login in your browser. This will update automatically.</p>
                        </div>
                    ) : (
                        <>
                            <input
                                className="input-field"
                                type="text"
                                placeholder="Instance (e.g. mastodon.social)"
                                value={mastodonInstance}
                                onChange={e => setMastodonInstance(e.target.value)}
                                onKeyDown={e => e.key === 'Enter' && startMastodonAuth()}
                            />
                            <button
                                className="btn btn-primary"
                                onClick={startMastodonAuth}
                                disabled={linkLoading}
                            >
                                {linkLoading ? 'Starting OAuth...' : 'Authorize in Browser'}
                            </button>
                        </>
                    )}
                    {linkError && <p className={styles.errorText}>{linkError}</p>}
                </div>
            ) : THREADIVERSE_PLATFORMS.includes(selectedPlatform) ? (
                <div className={styles.linkForm}>
                    <div className={styles.linkFormHeader}>
                        <strong>{getPlatformLabel(selectedPlatform)}</strong>
                        <button
                            className={styles.cancelBtn}
                            onClick={() => { setSelectedPlatform(null); setTviServerUrl(''); setTviUsername(''); setTviPassword(''); setLinkError(''); }}
                        >
                            Cancel
                        </button>
                    </div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: '12px 0' } as React.CSSProperties}>
                        <input
                            className="input-field"
                            type="text"
                            placeholder="Instance (e.g. lemmy.world)"
                            value={tviServerUrl}
                            onChange={e => setTviServerUrl(e.target.value)}
                        />
                        <input
                            className="input-field"
                            type="text"
                            placeholder="Username"
                            value={tviUsername}
                            onChange={e => setTviUsername(e.target.value)}
                        />
                        <input
                            className="input-field"
                            type="password"
                            placeholder="Password"
                            value={tviPassword}
                            onChange={e => setTviPassword(e.target.value)}
                            onKeyDown={e => e.key === 'Enter' && linkThreadiverseAccount()}
                        />
                        <button
                            className="btn btn-primary"
                            onClick={linkThreadiverseAccount}
                            disabled={tviLinkLoading}
                        >
                            {tviLinkLoading ? 'Linking...' : `Link ${selectedPlatform === 'lemmy' ? 'Lemmy' : 'PieFed'} Account`}
                        </button>
                    </div>
                    {linkError && <p className={styles.errorText}>{linkError}</p>}
                </div>
            ) : null}
        </div>
    );
}
