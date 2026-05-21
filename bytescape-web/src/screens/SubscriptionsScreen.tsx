import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useDataProvider } from '../providers';
import type { DataProvider } from '../providers/DataProvider';
import { useSubscriptionStore } from '../store/subscription';
import { Subscription, ApContentKind } from '../types';
import { AddSubscription } from '../components/settings/AddSubscription';
import { MigratePlatform } from '../components/settings/MigratePlatform';
import styles from './SubscriptionsScreen.module.css';

interface SubscriptionsScreenProps {
    onNavigateSettings?: () => void;
}

const KIND_EMOJI: Record<string, string> = {
    Microblog: '📝',
    ForumPost: '📋',
    ForumComment: '💬',
    Photo: '📸',
    Video: '🎬',
    Event: '📅',
};

const KIND_LABELS: Record<string, string> = {
    Microblog: 'Posts',
    ForumPost: 'Forums',
    ForumComment: 'Comments',
    Photo: 'Photos',
    Video: 'Videos',
    Event: 'Events',
};

/**
 * SubscriptionsScreen — dedicated view for managing fediverse/RSS subscriptions.
 * Shows subscriptions grouped by content kind with quick-add and migration.
 */
export function SubscriptionsScreen({ onNavigateSettings }: SubscriptionsScreenProps) {
    const dp = useDataProvider();
    const { subscriptions, loading, error, fetchSubscriptions, removeSubscription } = useSubscriptionStore();
    const [unsubscribing, setUnsubscribing] = useState<string | null>(null);
    const [showMigration, setShowMigration] = useState(false);
    const [activeKindFilter, setActiveKindFilter] = useState<ApContentKind | null>(null);

    useEffect(() => {
        fetchSubscriptions(dp);
    }, [dp, fetchSubscriptions]);

    const handleUnsubscribe = async (id: string) => {
        setUnsubscribing(id);
        try {
            await removeSubscription(dp, id);
        } catch (e) {
            alert(`Failed to unsubscribe: ${e}`);
        } finally {
            setUnsubscribing(null);
        }
    };

    const grouped = subscriptions.reduce((acc, sub) => {
        const kind = sub.ap_kind || 'Microblog';
        if (!acc[kind]) acc[kind] = [];
        acc[kind].push(sub);
        return acc;
    }, {} as Record<string, Subscription[]>);

    const filteredKinds = activeKindFilter
        ? { [activeKindFilter]: grouped[activeKindFilter] || [] }
        : grouped;

    const total = subscriptions.length;

    return (
        <div className={styles.subscriptionsScreen}>
            <div className={styles.header}>
                <h2>📡 Subscriptions</h2>
                <p className="text-muted text-sm">
                    Follow people, communities, and feeds across the fediverse.
                    {total > 0 && ` (${total} active)`}
                </p>
            </div>

            {/* Content-kind filter chips */}
            <div className={styles.kindFilterRow}>
                <button
                    className={`${styles.kindChip} ${!activeKindFilter ? styles.active : ''}`}
                    onClick={() => setActiveKindFilter(null)}
                >
                    🌐 All
                </button>
                {Object.entries(KIND_LABELS).map(([kind, label]) => (
                    <button
                        key={kind}
                        className={`${styles.kindChip} ${activeKindFilter === kind ? styles.active : ''}`}
                        onClick={() => setActiveKindFilter(kind as ApContentKind)}
                    >
                        {KIND_EMOJI[kind]} {label}
                    </button>
                ))}
            </div>

            {/* Community subscription quick-add (F31-1) */}
            <div className="card">
                <h3>! Join Community</h3>
                <CommunitySubscribeForm dp={dp} />
            </div>

            {/* Add subscription */}
            <div className="card">
                <h3>+ Add Subscription</h3>
                <AddSubscription />
            </div>

            {/* Subscriptions by kind */}
            {loading ? (
                <div className={styles.loading}>Loading subscriptions…</div>
            ) : error ? (
                <div className={styles.error}>Failed to load: {error}</div>
            ) : total === 0 ? (
                <div className="card">
                    <div className={styles.empty}>
                        <div style={{ fontSize: '2rem', marginBottom: 8 }}>📡</div>
                        <div style={{ fontWeight: 600, marginBottom: 4 }}>No subscriptions yet</div>
                        <div style={{ fontSize: '0.85rem', color: 'var(--text-muted)' }}>
                            Add a fediverse handle, community, or RSS feed above to get started.
                        </div>
                        <button
                            className="btn btn-primary"
                            style={{ marginTop: 12 }}
                            onClick={() => setShowMigration(true)}
                        >
                            Import from Previous Platform
                        </button>
                    </div>
                </div>
            ) : (
                Object.entries(filteredKinds).map(([kind, subs]) => {
                    if (!subs || subs.length === 0) return null;
                    return (
                        <div key={kind} className="card">
                            <h3>{KIND_EMOJI[kind] || '🌐'} {KIND_LABELS[kind] || kind} ({subs.length})</h3>
                            <div className={styles.subList}>
                                {subs.map(sub => (
                                    <div key={sub.id} className={styles.subRow}>
                                        <div className={styles.subInfo}>
                                            <span className={styles.subAddress}>
                                                {sub.label || sub.address}
                                            </span>
                                            <span className={styles.subMeta}>
                                                {sub.protocol}
                                                {sub.last_fetched_at > 0 && (
                                                    <> · Updated {new Date(sub.last_fetched_at * 1000).toLocaleDateString()}</>
                                                )}
                                            </span>
                                        </div>
                                        <button
                                            className={styles.unsubBtn}
                                            onClick={() => handleUnsubscribe(sub.id)}
                                            disabled={unsubscribing === sub.id}
                                        >
                                            {unsubscribing === sub.id ? '…' : 'Unsubscribe'}
                                        </button>
                                    </div>
                                ))}
                            </div>
                        </div>
                    );
                })
            )}

            {/* Migration wizard */}
            {showMigration && (
                <div className="card">
                    <h3>Import from Previous Platform</h3>
                    <MigratePlatform
                        onComplete={() => { setShowMigration(false); fetchSubscriptions(dp); }}
                        onCancel={() => setShowMigration(false)}
                    />
                </div>
            )}

            {/* Link to settings for write accounts */}
            {onNavigateSettings && (
                <div className="card" style={{ marginTop: 16 }}>
                    <p className="text-muted text-sm" style={{ marginBottom: 8 }}>
                        Want to post to external platforms? Configure write accounts in Settings.
                    </p>
                    <button className="btn" onClick={onNavigateSettings}>
                        Go to Settings →
                    </button>
                </div>
            )}
        </div>
    );
}

// ─── CommunitySubscribeForm (F31-1) ───

interface CommunitySubscribeFormProps {
    dp: DataProvider;
}

/**
 * Quick-add form for ActivityPub community subscriptions.
 * Detects `!` prefix, calls resolve_community_handle then subscribe_to.
 */
function CommunitySubscribeForm({ dp }: CommunitySubscribeFormProps) {
    const { addSubscription, fetchSubscriptions } = useSubscriptionStore();
    const [address, setAddress] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = address.trim();
        if (!trimmed.startsWith('!')) {
            setError('Community addresses must start with `!` (e.g. !rust@lemmy.ml)');
            return;
        }
        setError(null);
        setSubmitting(true);
        try {
            const resolved = await invoke<string>('resolve_community_handle', { handle: trimmed });
            await addSubscription(dp, resolved || trimmed, trimmed);
            setAddress('');
            await fetchSubscriptions(dp);
        } catch (err) {
            setError(`Failed: ${err}`);
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <form onSubmit={handleSubmit} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <input
                className="input-field"
                type="text"
                placeholder="!community@instance"
                value={address}
                onChange={e => setAddress(e.target.value)}
                style={{ flex: 1 }}
                disabled={submitting}
            />
            <button
                className="btn btn-primary"
                type="submit"
                disabled={submitting || !address.trim().startsWith('!')}
            >
                {submitting ? '…' : 'Subscribe'}
            </button>
            {error && <span style={{ color: 'var(--accent-red)', fontSize: '0.75rem' }}>{error}</span>}
        </form>
    );
}
