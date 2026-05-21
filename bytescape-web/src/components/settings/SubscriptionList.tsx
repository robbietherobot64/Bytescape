import { useState, useEffect } from 'react';
import { useDataProvider } from '../../providers';
import { useSubscriptionStore } from '../../store/subscription';
import { ApContentKind } from '../../types';
import styles from './SubscriptionList.module.css';

const KIND_EMOJI: Record<string, string> = {
    Microblog: '📝',
    ForumPost: '📋',
    ForumComment: '💬',
    Photo: '📸',
    Video: '🎬',
    Event: '📅',
};

function kindLabel(kind: ApContentKind | null): string {
    if (!kind) return 'All';
    return kind;
}

/**
 * Subscription list — shows all subscriptions with unsubscribe buttons.
 */
export function SubscriptionList() {
    const dp = useDataProvider();
    const { subscriptions, loading, error, fetchSubscriptions, removeSubscription } = useSubscriptionStore();
    const [unsubscribing, setUnsubscribing] = useState<string | null>(null);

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

    if (loading) return <div className={styles.loading}>Loading subscriptions…</div>;
    if (error) return <div className={styles.error}>Failed to load subscriptions: {error}</div>;

    return (
        <div className={styles.list}>
            {subscriptions.length === 0 ? (
                <div className={styles.empty}>
                    No subscriptions yet. Add one below to get started.
                </div>
            ) : (
                subscriptions.map(sub => (
                    <div key={sub.id} className={styles.row}>
                        <span className={styles.kindEmoji}>
                            {KIND_EMOJI[sub.ap_kind || ''] || '🌐'}
                        </span>
                        <div className={styles.info}>
                            <span className={styles.address}>{sub.label || sub.address}</span>
                            <span className={styles.kind}>{kindLabel(sub.ap_kind)}</span>
                        </div>
                        <button
                            className={styles.unsubBtn}
                            onClick={() => handleUnsubscribe(sub.id)}
                            disabled={unsubscribing === sub.id}
                        >
                            {unsubscribing === sub.id ? '…' : 'Unsubscribe'}
                        </button>
                    </div>
                ))
            )}
        </div>
    );
}
