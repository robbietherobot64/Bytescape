import { useState } from 'react';
import { useDataProvider } from '../../providers';
import { useSubscriptionStore } from '../../store/subscription';
import styles from './AddSubscription.module.css';

/**
 * Simple address format validation for fediverse handles and URLs.
 */
function validateAddress(address: string): string | null {
    const trimmed = address.trim();
    if (!trimmed) return 'Address is required';

    // Fediverse handle: @user@domain or !community@domain
    if (/^[@!][\w.-]+@[\w.-]+\.\w+$/.test(trimmed)) return null;

    // URL
    if (/^https?:\/\/[\w.-]+/.test(trimmed)) return null;

    // RSS URL
    if (/^[\w.-]+\.\w+\/.*\.xml$/.test(trimmed)) return null;

    return 'Enter a fediverse address (@user@domain, !community@domain) or a URL';
}

/**
 * Add subscription — text input with format validation.
 */
export function AddSubscription() {
    const dp = useDataProvider();
    const { addSubscription } = useSubscriptionStore();
    const [address, setAddress] = useState('');
    const [label, setLabel] = useState('');
    const [error, setError] = useState<string | null>(null);
    const [submitting, setSubmitting] = useState(false);

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        const validation = validateAddress(address);
        if (validation) {
            setError(validation);
            return;
        }
        setError(null);
        setSubmitting(true);
        try {
            await addSubscription(dp, address.trim(), label.trim() || null);
            setAddress('');
            setLabel('');
        } catch (e) {
            setError(`Failed to add subscription: ${e}`);
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <form className={styles.form} onSubmit={handleSubmit}>
            <div className={styles.row}>
                <input
                    className="input-field"
                    type="text"
                    placeholder="@user@domain, !community@domain, or URL"
                    value={address}
                    onChange={e => setAddress(e.target.value)}
                    style={{ flex: 2 }}
                />
                <input
                    className="input-field"
                    type="text"
                    placeholder="Label (optional)"
                    value={label}
                    onChange={e => setLabel(e.target.value)}
                    style={{ flex: 1 }}
                />
                <button
                    className="btn btn-primary"
                    type="submit"
                    disabled={submitting || !address.trim()}
                >
                    {submitting ? '…' : '+ Subscribe'}
                </button>
            </div>
            {error && <p className={styles.error}>{error}</p>}
        </form>
    );
}
