import { useState } from 'react';
import { useDataProvider } from '../../providers';
import styles from './MigratePlatform.module.css';

type Platform = 'mastodon' | 'lemmy' | 'piefed' | 'mbin' | 'pixelfed' | 'peertube';

const PLATFORMS: { id: Platform; emoji: string; label: string }[] = [
    { id: 'mastodon', emoji: '🐘', label: 'Mastodon' },
    { id: 'lemmy', emoji: '👽', label: 'Lemmy' },
    { id: 'piefed', emoji: '🥧', label: 'PieFed' },
    { id: 'mbin', emoji: '📚', label: 'mbin' },
    { id: 'pixelfed', emoji: '📷', label: 'Pixelfed' },
    { id: 'peertube', emoji: '📺', label: 'PeerTube' },
];

interface MigratePlatformProps {
    onComplete?: () => void;
    onCancel?: () => void;
}

/**
 * Migration wizard — select platform, enter instance, start migration.
 */
export function MigratePlatform({ onComplete, onCancel }: MigratePlatformProps) {
    const dp = useDataProvider();
    const [platform, setPlatform] = useState<Platform | null>(null);
    const [instance, setInstance] = useState('');
    const [username, setUsername] = useState('');
    const [password, setPassword] = useState('');
    const [migrating, setMigrating] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [result, setResult] = useState<{ posts: number; follows: number; subs: number } | null>(null);

    const handleMigrate = async () => {
        if (!platform || !instance.trim()) return;
        setMigrating(true);
        setError(null);
        try {
            const res = await dp.migrateFromPlatform(platform, instance.trim(), password.trim() || null);
            setResult({ posts: res.posts_imported, follows: res.follows_migrated, subs: res.subscriptions_created });
        } catch (e) {
            setError(`Migration failed: ${e}`);
        } finally {
            setMigrating(false);
        }
    };

    if (result) {
        return (
            <div className={styles.result}>
                <h4>✅ Migration Complete</h4>
                <ul>
                    <li>{result.posts} posts imported</li>
                    <li>{result.follows} follows migrated</li>
                    <li>{result.subs} subscriptions created</li>
                </ul>
                <button className="btn btn-primary" onClick={onComplete}>Done</button>
            </div>
        );
    }

    return (
        <div className={styles.wizard}>
            {!platform ? (
                <div>
                    <h4>Import from Previous Platform</h4>
                    <p className="text-muted text-sm">Select the platform you want to migrate from:</p>
                    <div className={styles.platformGrid}>
                        {PLATFORMS.map(p => (
                            <button
                                key={p.id}
                                className={styles.platformBtn}
                                onClick={() => setPlatform(p.id)}
                            >
                                <span className={styles.platformEmoji}>{p.emoji}</span>
                                {p.label}
                            </button>
                        ))}
                    </div>
                    <button className="btn btn-ghost" onClick={onCancel}>Cancel</button>
                </div>
            ) : (
                <div>
                    <h4>Import from {PLATFORMS.find(p => p.id === platform)?.emoji} {PLATFORMS.find(p => p.id === platform)?.label}</h4>
                    <div className={styles.fields}>
                        <input
                            className="input-field"
                            type="text"
                            placeholder="Instance (e.g. mastodon.social)"
                            value={instance}
                            onChange={e => setInstance(e.target.value)}
                        />
                        <input
                            className="input-field"
                            type="text"
                            placeholder="Username (optional for public import)"
                            value={username}
                            onChange={e => setUsername(e.target.value)}
                        />
                        <input
                            className="input-field"
                            type="password"
                            placeholder="Password/token (optional)"
                            value={password}
                            onChange={e => setPassword(e.target.value)}
                        />
                    </div>
                    {error && <p className={styles.error}>{error}</p>}
                    <div className={styles.actions}>
                        <button className="btn btn-ghost" onClick={() => setPlatform(null)}>Back</button>
                        <button
                            className="btn btn-primary"
                            onClick={handleMigrate}
                            disabled={migrating || !instance.trim()}
                        >
                            {migrating ? 'Migrating…' : 'Start Migration'}
                        </button>
                    </div>
                </div>
            )}
        </div>
    );
}
