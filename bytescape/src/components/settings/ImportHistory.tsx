import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { LinkedAccount } from '../../types';
import styles from './ImportHistory.module.css';

interface ImportHistoryProps {
    onShowMigration?: () => void;
}

function formatDate(ts: number): string {
    return new Date(ts * 1000).toLocaleDateString(undefined, { month: 'short', year: 'numeric' });
}

/**
 * Import history — shows archived accounts with import metadata.
 */
export function ImportHistory({ onShowMigration }: ImportHistoryProps) {
    const [accounts, setAccounts] = useState<LinkedAccount[]>([]);

    useEffect(() => {
        loadAccounts();
    }, []);

    async function loadAccounts() {
        try {
            const all = await invoke<LinkedAccount[]>('list_linked_accounts');
            setAccounts(all.filter(a => a.archived));
        } catch {
            setAccounts([]);
        }
    }

    return (
        <div className={styles.section}>
            <div className={styles.label}>Imported History</div>
            {accounts.length === 0 ? (
                <div className={styles.empty}>
                    No imported history. Import from a previous platform to bring your posts and follows.
                </div>
            ) : (
                accounts.map(account => (
                    <div key={account.identifier} className={styles.row}>
                        <span className={styles.emoji}>📦</span>
                        <div className={styles.info}>
                            <span className={styles.handle}>{account.display_handle}</span>
                            <span className={styles.meta}>
                                Imported {formatDate(account.connected_at)}
                            </span>
                        </div>
                    </div>
                ))
            )}
            <button className={styles.importBtn} onClick={onShowMigration}>
                + Import from Platform
            </button>
        </div>
    );
}
