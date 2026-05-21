import { AuthStatus } from '../../types';

interface IdentitySectionProps {
    auth: AuthStatus | null;
    onLogout: () => void;
}

/**
 * Identity section — shows current AP actor and web_did.
 */
export function IdentitySection({ auth, onLogout }: IdentitySectionProps) {
    return (
        <div>
            <h3>✨ Your Identity</h3>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
                <div>
                    <p className="text-muted text-sm" style={{ margin: 0 }}>
                        AP Actor: <strong>@{auth?.local_username || auth?.handle}</strong>
                    </p>
                    {auth?.web_did && (
                        <p className="text-xs text-muted" style={{ opacity: 0.7, margin: '4px 0 0' }}>
                            Web DID: {auth.web_did.substring(0, 40)}{auth.web_did.length > 40 ? '...' : ''}
                            <button
                                onClick={() => {
                                    navigator.clipboard.writeText(auth.web_did || '');
                                    alert('DID copied to clipboard');
                                }}
                                style={{ background: 'none', border: 'none', color: 'var(--accent-purple)', cursor: 'pointer', marginLeft: 8 }}
                            >
                                Copy
                            </button>
                        </p>
                    )}
                </div>
                <button className="btn btn-danger" onClick={onLogout}>
                    Sign Out
                </button>
            </div>
        </div>
    );
}
