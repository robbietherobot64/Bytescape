import React from 'react';
import styles from './ChatComposer.module.css';

interface ChatComposerProps {
    messageInput: string;
    onInputChange: (value: string) => void;
    onSend: () => void;
    isSending: boolean;
    activeIsLive: boolean;
}

/**
 * Chat composer area — message input + send button.
 * Extracted from ChatScreen.tsx (F28-6).
 */
export function ChatComposer({ messageInput, onInputChange, onSend, isSending, activeIsLive }: ChatComposerProps) {
    if (!activeIsLive) {
        return (
            <div className={styles.chatInputBar + ' ' + styles.chatReadonly}>
                📚 Archived conversation — read only
            </div>
        );
    }

    return (
        <div className={styles.chatInputBar}>
            <input
                type="text"
                className={styles.chatInputField}
                placeholder="Type a message…"
                value={messageInput}
                onChange={e => onInputChange(e.target.value)}
                onKeyDown={e => e.key === 'Enter' && onSend()}
                disabled={isSending}
            />
            <button
                className={styles.chatSendBtn}
                onClick={onSend}
                disabled={!messageInput.trim() || isSending}
            >
                {isSending ? '…' : 'Send'}
            </button>
        </div>
    );
}
