import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { LinkedAccount } from '../../types';
import styles from './WriteAccounts.module.css';

interface WriteAccountsProps {
    onAuthUpdated?: (auth: any) => void;
}

/**
 * Write accounts — shows linked accounts with write_capable=true.
 */
export function WriteAccounts({ onAuthUpdated }: WriteAccountsProps) {
    const [accounts, setAccounts] = useState<LinkedAccount[]>([]);
    const [disconnecting, setDisconnecting] = useState<string | null>(null);

    useEffect(() => {
        loadAccounts();
    }, []);

    async function loadAccounts() {
        try {
            const all = await invoke<LinkedAccount[]>('list_linked_accounts');
            setAccounts(all.filter(a => a.write_capable && !a.archived));
        } catch {
            setAccounts([]);
        }
    }

    async function handleDisconnect(account: LinkedAccount) {
        setDisconnecting(account.identifier);
        try {
            try {
                await invoke('unlink_account', { protocol: account.protocol, identifier: account.identifier });
            } catch {
                if (account.protocol === 'bluesky') {
                    await invoke('logout_bluesky');
                }
            }
            await loadAccounts();
            if (onAuthUpdated) {
                invoke<any>('check_auth_status').then(status => {
                    if (status) onAuthUpdated(status);
                }).catch(() => {});
            }
        } catch (e) {
            alert(`Failed to disconnect: ${e}`);
        } finally {
            setDisconnecting(null);
        }
    }

    function getProtocolEmoji(protocol: string) {
        return protocol === 'bluesky' ? '🦋' : protocol === 'activitypub' ? '🌐' : '🔗';
    }

    return (
        <div className={styles.section}>
            <div className={styles.label}>Linked Write Accounts</div>
            {accounts.length === 0 ? (
                <div className={styles.empty}>No write accounts linked. Connect an account to post externally.</div>
            ) : (
                accounts.map(account => (
                    <div key={account.identifier} className={styles.row}>
                        <span className={styles.emoji}>{getProtocolEmoji(account.protocol)}</span>
                        <div className={styles.info}>
                            <span className={styles.handle}>{account.display_handle}</span>
                            <span className={styles.protocol}>
                                {account.protocol === 'bluesky' ? 'for Bluesky posting' : 'for AP posting'}
                            </span>
                        </div>
                        <button
                            className={styles.disconnectBtn}
                            onClick={() => handleDisconnect(account)}
                            disabled={disconnecting === account.identifier}
                        >
                            {disconnecting === account.identifier ? '…' : 'Disconnect'}
                        </button>
                    </div>
                ))
            )}
        </div>
    );
}
