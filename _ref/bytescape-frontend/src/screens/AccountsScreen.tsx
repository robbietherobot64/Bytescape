import { useState, useEffect, useCallback } from 'react';
import { accountApi, apiRaw, rssApi, importApi, userFromToken, oauthApi, muteApi, type LinkedAccount, type MutedAccount } from '../utils/api';

function displayExternalName(username: string): string {
  return username.replace(/@https?:\/\//g, '@').replace(/https?:\/\//g, '');
}

type AddMethod = 'none' | 'bluesky' | 'fediverse' | 'import' | 'import-guide';

export default function AccountsScreen() {
  const [accounts, setAccounts] = useState<LinkedAccount[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [addMethod, setAddMethod] = useState<AddMethod>('none');

  // Bluesky credential form
  const [bsHandle, setBsHandle] = useState('');
  const [bsPassword, setBsPassword] = useState('');

  // Fediverse credential form
  const [fedInstance, setFedInstance] = useState('');
  const [fedEmail, setFedEmail] = useState('');
  const [fedPassword, setFedPassword] = useState('');
  const [fedPlatform, setFedPlatform] = useState('');
  const [fedPlatformDetected, setFedPlatformDetected] = useState(false);

  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState('');
  const [formSuccess, setFormSuccess] = useState('');
  const [deleting, setDeleting] = useState(false);
  const [showDeleteModal, setShowDeleteModal] = useState(false);
  const [deleteConfirmInput, setDeleteConfirmInput] = useState('');
  const [exporting, setExporting] = useState(false);

  // Import
  const [importFile, setImportFile] = useState<File | null>(null);
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<{ imported: number; errors: string[] } | null>(null);
  const [importPhase, setImportPhase] = useState('');

  // Import guide
  const [guidePlatform, setGuidePlatform] = useState('');
  const [guideStep, setGuideStep] = useState(0);

  // RSS subscription
  const [rssUrl, setRssUrl] = useState('');
  const [rssSubscriptions, setRssSubscriptions] = useState<any[]>([]);

  // Muted accounts
  const [mutedAccounts, setMutedAccounts] = useState<MutedAccount[]>([]);
  const [loadingMuted, setLoadingMuted] = useState(false);

  const loadAccounts = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const accts = await accountApi.list();
      setAccounts(accts);
    } catch (e: any) {
      setError(e.message || 'Failed to load accounts');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { loadAccounts(); }, [loadAccounts]);

  // Load RSS subscriptions
  useEffect(() => {
    rssApi.list().then(setRssSubscriptions).catch(() => {});
  }, []);

  // Load muted accounts
  useEffect(() => {
    setLoadingMuted(true);
    muteApi.list()
      .then(res => setMutedAccounts(res.accounts || []))
      .catch(() => {})
      .finally(() => setLoadingMuted(false));
  }, []);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    if (params.get('provider') && params.get('success') === 'true') {
      window.history.replaceState({}, '', '/app');
      setFormSuccess(`${params.get('provider')} account linked successfully!`);
      loadAccounts();
      window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
    }
    if (sessionStorage.getItem('oauth_pending') === 'true') {
      sessionStorage.removeItem('oauth_pending');
      sessionStorage.removeItem('oauth_method');
      sessionStorage.removeItem('oauth_instance');
      loadAccounts();
    }
  }, [loadAccounts]);

  const handleBlueskyLink = async () => {
    setSubmitting(true);
    setFormError('');
    setFormSuccess('');
    try {
      const result = await oauthApi.blueskyAuthorize();
      if (result.url) {
        sessionStorage.setItem('oauth_method', 'bluesky');
        window.location.href = result.url;
      } else {
        setFormError('Failed to start Bluesky OAuth flow');
        setSubmitting(false);
      }
    } catch (e: any) {
      setFormError(e.message || 'Failed to link Bluesky account');
      setSubmitting(false);
    }
  };

  const handleFediverseLink = async () => {
    if (!fedInstance || !fedEmail || !fedPassword) {
      setFormError('Instance URL, email, and password are required.');
      return;
    }
    setSubmitting(true);
    setFormError('');
    setFormSuccess('');
    try {
      const result = await accountApi.linkWithCredentials({
        provider: 'fediverse',
        identifier: fedEmail,
        password: fedPassword,
        instance: fedInstance,
      });
      setFormSuccess(`Linked ${displayExternalName(result.external_username)}`);
      setFedInstance('');
      setFedEmail('');
      setFedPassword('');
      setAddMethod('none');
      try { await accountApi.refreshFollows(); } catch {}
      loadAccounts();
      localStorage.setItem('last_linked_provider', fedPlatform === 'lemmy' ? 'Lemmy' : 'Mastodon');
      window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
    } catch (e: any) {
      setFormError(e.message || 'Failed to link account');
    } finally {
      setSubmitting(false);
    }
  };

  const handleFediverseDetect = async () => {
    if (!fedInstance) {
      setFormError('Instance URL is required.');
      return;
    }
    setSubmitting(true);
    setFormError('');
    try {
      console.log('[fediverse_detect] Calling fediverseAuthorize for:', fedInstance);
      const result = await accountApi.fediverseAuthorize(fedInstance);
      console.log('[fediverse_detect] Result:', result);
      if (result.auth_url) {
        console.log('[fediverse_detect] Redirecting to OAuth URL');
        sessionStorage.setItem('oauth_pending', 'true');
        sessionStorage.setItem('oauth_method', 'fediverse');
        sessionStorage.setItem('oauth_instance', fedInstance);
        window.location.href = result.auth_url;
      } else if (result.requires_credentials) {
        console.log('[fediverse_detect] Requires credentials, platform:', result.platform);
        setFedPlatform(result.platform);
        setFedPlatformDetected(true);
      } else {
        console.log('[fediverse_detect] Unsupported platform');
        setFormError('Unsupported platform. Try a different instance.');
      }
    } catch (e: any) {
      console.error('[fediverse_detect] Error:', e);
      let msg = e.message || 'Failed to detect platform';
      msg = msg.replace(/<[^>]*>/g, '').trim();
      if (msg.length > 200) msg = msg.substring(0, 200) + '...';
      setFormError(msg);
    } finally {
      setSubmitting(false);
    }
  };

  const handleUnlink = async (id: string) => {
    if (!confirm('Unlink this account?')) return;
    try {
      await accountApi.unlink(id);
      loadAccounts();
    } catch (e: any) {
      setError(e.message || 'Failed to unlink');
    }
  };

  const handleAddRss = async () => {
    if (!rssUrl) return;
    setSubmitting(true);
    setFormError('');
    setFormSuccess('');
    try {
      const newSub = await rssApi.create(rssUrl);
      setRssUrl('');
      setFormSuccess('RSS feed added');
      setRssSubscriptions(prev => [newSub, ...prev]);
      window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
    } catch (e: any) {
      setFormError(e.message || 'Failed to add RSS feed');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="screen accounts-screen">
      {error && <div className="error-text" style={{ margin: '8px 20px' }}>{error}</div>}
      {formError && <div className="error-text" style={{ margin: '8px 20px' }}>{formError}</div>}
      {formSuccess && <div className="success-text" style={{ margin: '8px 20px' }}>{formSuccess}</div>}

      <div className="accounts-scroll">
        {loading ? (
          <div className="empty-feed"><p>Loading...</p></div>
        ) : accounts.length === 0 ? (
          <div className="empty-feed">
            <p>No accounts linked yet. Add one below.</p>
          </div>
        ) : (
          <div className="accounts-list">
            {accounts.map(acct => (
              <div key={acct.id} className="account-card">
                <div className="account-card-top">
                  <div className="account-provider">
                    <span className={`provider-badge ${acct.provider}`}>
                      {acct.provider === 'bluesky' ? '🦋' : '🐘'} {acct.provider}
                    </span>
                  </div>
                  <div className="account-info">
                    <span className="account-handle">{displayExternalName(acct.external_username)}</span>
                    <span className="account-date">Linked {formatDate(acct.created_at)}</span>
                  </div>
                  <button className="btn" onClick={() => handleUnlink(acct.id)} style={{ padding: '4px 12px', fontSize: 11, flexShrink: 0 }}>UNLINK</button>
                </div>
                <div className="account-card-stats">
                  <div className="account-stat">
                    <span className="stat-value">{acct.posts}</span>
                    <span className="stat-label">Posts</span>
                  </div>
                  <div className="account-stat">
                    <span className="stat-value">{acct.following}</span>
                    <span className="stat-label">Following</span>
                  </div>
                  <div className="account-stat">
                    <span className="stat-value">{acct.followers}</span>
                    <span className="stat-label">Followers</span>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}

        <div className="accounts-add-section">
          <h2 className="section-title">Add Account</h2>

          {addMethod === 'none' && (
            <div className="add-methods">
              <div className="link-card" onClick={() => setAddMethod('bluesky')}>
                <span className="link-card-icon">🦋</span>
                <div className="link-card-info">
                  <span className="link-card-title">Bluesky</span>
                  <span className="link-card-desc">Link with OAuth (secure)</span>
                </div>
              </div>
              <div className="link-card" onClick={() => setAddMethod('fediverse')}>
                <span className="link-card-icon">🐘</span>
                <div className="link-card-info">
                  <span className="link-card-title">Fediverse Account</span>
                  <span className="link-card-desc">Mastodon, Pixelfed, Lemmy — auto-detected</span>
                </div>
              </div>
            </div>
          )}

          {addMethod === 'bluesky' && (
            <div className="link-form">
              <h3 className="link-form-title">🦋 Link Bluesky Account</h3>
              <p className="link-form-help">
                You'll be redirected to Bluesky to authorize Bytescape.
                No password needed — uses secure OAuth.
              </p>
              <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
                <button className="btn" onClick={handleBlueskyLink} disabled={submitting}>
                  {submitting ? 'Redirecting...' : '> CONNECT WITH BLUESKY'}
                </button>
                <button className="btn" onClick={() => { setAddMethod('none'); setFormError(''); }}>Cancel</button>
              </div>
            </div>
          )}

          {addMethod === 'fediverse' && !fedPlatformDetected && (
            <div className="link-form">
              <h3 className="link-form-title">🐘 Link Fediverse Account</h3>
              <p className="link-form-help">
                Enter your instance URL. We'll detect the platform and show the right login method.
              </p>
              <div className="form-group">
                <label>Instance URL</label>
                <input className="input-field" placeholder="mastodon.social, lemmy.world, etc." value={fedInstance} onChange={e => setFedInstance(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleFediverseDetect()} />
              </div>
              <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
                <button className="btn" onClick={handleFediverseDetect} disabled={submitting}>
                  {submitting ? 'Detecting...' : 'Continue'}
                </button>
                <button className="btn" onClick={() => { setAddMethod('none'); setFormError(''); setFedInstance(''); }}>Cancel</button>
              </div>
            </div>
          )}

          {addMethod === 'fediverse' && fedPlatformDetected && fedPlatform === 'lemmy' && (
            <div className="link-form">
              <h3 className="link-form-title">🦊 Link Lemmy Account</h3>
              <p className="link-form-help">
                Enter your Lemmy credentials to import your communities.
              </p>
              <div className="form-group">
                <label>Username or Email</label>
                <input className="input-field" placeholder="your_username or you@example.com" value={fedEmail} onChange={e => setFedEmail(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleFediverseLink()} />
              </div>
              <div className="form-group">
                <label>Password</label>
                <input className="input-field" type="password" placeholder="Your Lemmy password" value={fedPassword} onChange={e => setFedPassword(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleFediverseLink()} />
              </div>
              <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
                <button className="btn" onClick={handleFediverseLink} disabled={submitting}>
                  {submitting ? 'Linking...' : 'Link Account'}
                </button>
                <button className="btn" onClick={() => { setFedPlatformDetected(false); setFedEmail(''); setFedPassword(''); }}>Back</button>
              </div>
            </div>
          )}
        </div>

        {/* Archive Import */}
        <div className="account-card" style={{ marginTop: 24 }}>
          <div className="account-card-header" style={{ display: 'flex', alignItems: 'center', gap: 12, padding: '14px 16px 10px' }}>
            <span style={{ fontSize: 24 }}>📦</span>
            <div>
              <div style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--text-primary)' }}>Import Data Archive</div>
              <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Facebook, Instagram, or Threads GDPR export</div>
            </div>
          </div>
          <div className="account-card-body" style={{ padding: '0 16px 14px' }}>
            {addMethod !== 'import' && addMethod !== 'import-guide' && (
              <>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 8 }}>
                  <button className="btn" onClick={() => setAddMethod('import')} style={{ fontSize: 13, padding: '8px 16px' }}>
                    📁 I have my archive
                  </button>
                  <button className="btn" onClick={() => setAddMethod('import-guide')} style={{ fontSize: 13, padding: '8px 16px' }}>
                    📋 Guide me to request data
                  </button>
                </div>
              </>
            )}

            {addMethod === 'import' && (
              <div style={{ marginTop: 12 }}>
                <p style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 8 }}>
                  Upload your GDPR archive ZIP. We auto-detect Facebook, Instagram, or Threads.
                </p>
                <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                  <input
                    type="file"
                    accept=".zip"
                    style={{ fontSize: 13 }}
                    onChange={e => setImportFile(e.target.files?.[0] || null)}
                    disabled={importing}
                  />
                  <button
                    className="btn"
                    onClick={async () => {
                      if (!importFile) return;
                      setImporting(true);
                      setImportResult(null);
                      setImportPhase('Uploading...');
                      try {
                        const token = localStorage.getItem('bytescape_token') || '';
                        const formData = new FormData();
                        formData.append('file', importFile);
                        const res = await fetch('/api/import/stream', {
                          method: 'POST',
                          headers: { 'Authorization': `Bearer ${token}` },
                          body: formData,
                        });
                        const reader = res.body?.getReader();
                        if (!reader) throw new Error('No response body');
                        let imported = 0;
                        let errors: string[] = [];
                        const decoder = new TextDecoder();
                        let buf = '';
                        while (true) {
                          const { done, value } = await reader.read();
                          if (done) break;
                          buf += decoder.decode(value, { stream: true });
                          const lines = buf.split('\n');
                          buf = lines.pop() || '';
                          for (const line of lines) {
                            if (line.startsWith('data: ')) {
                              try {
                                const evt = JSON.parse(line.slice(6));
                                if (evt.type === 'phase') setImportPhase(evt.phase);
                                if (evt.type === 'post') imported++;
                                if (evt.type === 'error') errors.push(evt.message);
                                if (evt.type === 'complete') {
                                  imported = evt.imported;
                                  errors = evt.errors || errors;
                                  setImportPhase('Complete');
                                }
                              } catch {}
                            }
                          }
                        }
                        setImportResult({ imported, errors });
                        loadAccounts();
                        window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
                      } catch (e: any) {
                        setImportResult({ imported: 0, errors: [e.message || 'Upload failed'] });
                        setImportPhase('Failed');
                      } finally {
                        setImporting(false);
                      }
                    }}
                    disabled={!importFile || importing}
                    style={{ fontSize: 13, padding: '8px 20px' }}
                  >
                    {importing ? 'Importing...' : 'Upload Archive'}
                  </button>
                  <button className="btn" onClick={() => { setAddMethod('none'); setImportResult(null); setImportPhase(''); }} style={{ fontSize: 13, padding: '8px 16px' }}>
                    Cancel
                  </button>
                </div>
                {importing && importPhase && (
                  <div style={{ marginTop: 8, fontSize: 13, color: 'var(--text-muted)' }}>
                    <span style={{ color: importPhase === 'Complete' ? '#4caf50' : importPhase === 'Failed' ? 'var(--danger)' : 'var(--accent)' }}>
                      {importPhase === 'Complete' ? '✅ ' : importPhase === 'Failed' ? '❌ ' : '> '}{importPhase}
                    </span>
                    {importPhase !== 'Complete' && importPhase !== 'Failed' && (
                      <span style={{ animation: 'blink 1s infinite', marginLeft: 2 }}>▋</span>
                    )}
                  </div>
                )}
                {importResult && (
                  <div style={{ marginTop: 8, color: importResult.errors.length > 0 && importResult.imported === 0 ? 'var(--danger)' : '#4caf50', fontSize: 13 }}>
                    {importResult.imported > 0 && `✅ Imported ${importResult.imported} items`}
                    {importResult.errors.length > 0 && (
                      <ul style={{ color: 'var(--danger)', fontSize: 12, paddingLeft: 16, margin: '4px 0 0' }}>
                        {importResult.errors.slice(0, 5).map((err, i) => <li key={i}>{err}</li>)}
                      </ul>
                    )}
                  </div>
                )}
              </div>
            )}

            {addMethod === 'import-guide' && (
              <div style={{ marginTop: 12 }}>
                <p style={{ fontSize: 13, color: 'var(--text-muted)', marginBottom: 10 }}>
                  All Meta platforms use the same data request page:
                </p>
                <a href="https://accountscenter.facebook.com/info_and_permissions/dyi" target="_blank" rel="noopener" className="btn" style={{ fontSize: 13, padding: '8px 16px', textDecoration: 'none', display: 'inline-block', marginBottom: 10 }}>
                  Open Meta Data Request ↗
                </a>
                <ol style={{ fontSize: 12, color: 'var(--text-muted)', paddingLeft: 20, lineHeight: 1.8 }}>
                  <li>Click the link above and log into your Facebook/Instagram/Threads account</li>
                  <li>Select <strong>Download your information</strong></li>
                  <li>Choose <strong>JSON</strong> format (recommended for best import fidelity)</li>
                  <li>Select all categories you want to import</li>
                  <li>Click <strong>Submit request</strong> — it may take 1-2 days to prepare</li>
                  <li>You'll get an email when your archive is ready to download</li>
                  <li>Come back here and click <strong>I have my archive</strong> to upload it</li>
                </ol>
                <button className="btn" onClick={() => setAddMethod('import')} style={{ fontSize: 13, padding: '8px 16px', marginTop: 8 }}>
                  I have my archive ready →
                </button>
              </div>
            )}
          </div>
        </div>

        <div className="accounts-import-section">
          <h2 className="section-title">Export</h2>
          <div className="import-export-grid">
            <button
              className="btn btn-block"
              style={{ marginTop: 8 }}
              disabled={exporting}
              onClick={async () => {
                setExporting(true);
                try {
                  await accountApi.exportData();
                } catch (e: any) {
                  alert('Export failed: ' + (e.message || 'Unknown error'));
                } finally {
                  setExporting(false);
                }
              }}
            >
              {exporting ? 'Exporting...' : '📤 Export My Data'}
            </button>
          </div>
        </div>

        <div className="accounts-import-section">
          <h2 className="section-title">RSS Feeds</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: 12, marginBottom: 12 }}>
            Subscribe to any RSS/Atom feed — YouTube channels, Reddit users, blogs, Mastodon profiles, and more.
          </p>
          <div style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
            <input
              type="text"
              placeholder="Paste any URL — YouTube, Reddit, Mastodon, blog, or RSS feed..."
              value={rssUrl}
              onChange={e => setRssUrl(e.target.value)}
              onKeyDown={e => { if (e.key === 'Enter') handleAddRss(); }}
              style={{
                flex: 1, padding: '8px 12px', fontSize: 13,
                background: 'var(--bg-primary)', color: 'var(--text-primary)',
                border: '1px solid var(--border-color)', borderRadius: 6,
              }}
            />
            <button
              className="btn"
              onClick={handleAddRss}
              disabled={!rssUrl.trim()}
              style={{
                background: rssUrl.trim() ? 'var(--accent)' : 'var(--border-color)',
                color: '#000', border: 'none', padding: '8px 16px', fontWeight: 600,
              }}
            >
              + Add
            </button>
          </div>
          {rssSubscriptions.length > 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, maxHeight: 200, overflowY: 'auto' }}>
              {rssSubscriptions.map(sub => (
                <div key={sub.id} style={{
                  display: 'flex', alignItems: 'center', gap: 8,
                  padding: '8px 10px', border: '1px solid var(--border-color)',
                  borderRadius: 6, background: 'rgba(0,0,0,0.15)',
                }}>
                  <span style={{ fontSize: 12 }}>📡</span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: 13, color: 'var(--text-primary)', fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {sub.label}
                    </div>
                    <div style={{ fontSize: 11, color: 'var(--text-muted)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {sub.url}
                    </div>
                  </div>
                  <button
                    onClick={async () => {
                      try {
                        await rssApi.delete(sub.id);
                        setRssSubscriptions(prev => prev.filter(s => s.id !== sub.id));
                      } catch {}
                    }}
                    style={{
                      background: 'none', border: 'none', color: 'var(--text-muted)',
                      cursor: 'pointer', fontSize: 14, padding: '4px',
                    }}
                    title="Unsubscribe"
                  >
                    ×
                  </button>
                </div>
              ))}
            </div>
          )}
          {rssSubscriptions.length === 0 && (
            <p style={{ color: 'var(--text-muted)', fontSize: 12, textAlign: 'center', padding: '8px 0' }}>
              No RSS feeds yet. Add one above.
            </p>
          )}
        </div>

        <div className="accounts-import-section">
          <h2 className="section-title">🔇 Muted Accounts</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: 12, marginBottom: 12 }}>
            Posts from muted accounts are hidden from your feed. You can mute accounts from the ⋯ menu on any post.
          </p>
          {loadingMuted && (
            <p style={{ color: 'var(--text-muted)', fontSize: 12 }}>Loading...</p>
          )}
          {!loadingMuted && mutedAccounts.length === 0 && (
            <p style={{ color: 'var(--text-muted)', fontSize: 12, textAlign: 'center', padding: '8px 0' }}>
              No muted accounts.
            </p>
          )}
          {mutedAccounts.length > 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, maxHeight: 200, overflowY: 'auto' }}>
              {mutedAccounts.map(ma => (
                <div key={ma.id} style={{
                  display: 'flex', alignItems: 'center', gap: 8,
                  padding: '8px 10px', border: '1px solid var(--border-color)',
                  borderRadius: 6, background: 'rgba(0,0,0,0.15)',
                }}>
                  <span style={{ fontSize: 12 }}>🔇</span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: 13, color: 'var(--text-primary)', fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {ma.muted_handle || ma.muted_did || 'Unknown'}
                    </div>
                    <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                      {ma.muted_type === 'block' ? 'Blocked' : 'Muted'} · {new Date(ma.muted_at).toLocaleDateString()}
                    </div>
                  </div>
                  <button
                    onClick={async () => {
                      if (!ma.muted_did) return;
                      try {
                        await muteApi.unmute(ma.muted_did);
                        setMutedAccounts(prev => prev.filter(a => a.id !== ma.id));
                        window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
                      } catch {}
                    }}
                    style={{
                      background: 'none', border: '1px solid var(--border-color)',
                      color: 'var(--text-secondary)', cursor: 'pointer', fontSize: 11,
                      padding: '4px 10px', borderRadius: 4,
                    }}
                    title="Unmute"
                  >
                    Unmute
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="accounts-import-section" style={{ marginTop: 24 }}>
          <button
            className="btn"
            style={{ background: 'var(--danger)', color: '#fff', border: 'none', padding: '10px 24px' }}
            onClick={() => setShowDeleteModal(true)}
          >
            Delete Account
          </button>
        </div>
      </div>

      {showDeleteModal && (
        <div
          onClick={(e) => { if (e.target === e.currentTarget) setShowDeleteModal(false); }}
          style={{
            position: 'fixed', top: 0, left: 0, right: 0, bottom: 0,
            background: 'rgba(0,0,0,0.7)', display: 'flex', alignItems: 'center', justifyContent: 'center',
            zIndex: 2000,
          }}
        >
          <div style={{
            background: 'var(--bg-secondary, #1a1a2e)', border: '2px solid var(--danger)',
            borderRadius: 12, padding: 24, maxWidth: 440, width: '90%',
            maxHeight: '80vh', overflowY: 'auto',
          }}>
            <h2 style={{ color: 'var(--danger)', fontFamily: 'var(--font-retro)', fontSize: 18, marginTop: 0, marginBottom: 12 }}>
              Delete your account
            </h2>
            <p style={{ color: 'var(--text-primary)', fontSize: 13, marginBottom: 14 }}>
              This action cannot be undone. All your data will be permanently deleted.
            </p>
            <div style={{ marginBottom: 14 }}>
              <h3 style={{ fontSize: 12, color: 'var(--text-primary)', marginBottom: 6 }}>What will be deleted:</h3>
              <ul style={{ color: 'var(--text-muted)', fontSize: 12, paddingLeft: 18, margin: 0, lineHeight: 1.6 }}>
                <li>Your profile, posts, and media</li>
                <li>All messages (E2EE)</li>
                <li>All imported data and connections</li>
                <li>Linked platform connections (not the accounts themselves)</li>
              </ul>
            </div>
            <div style={{ marginBottom: 14, padding: '8px 12px', background: 'var(--surface-secondary)', borderRadius: 6 }}>
              <h3 style={{ fontSize: 12, color: 'var(--text-primary)', marginBottom: 4 }}>What will NOT be deleted:</h3>
              <ul style={{ color: 'var(--text-muted)', fontSize: 12, paddingLeft: 18, margin: 0, lineHeight: 1.6 }}>
                <li>Posts federated to other instances (they control their copy)</li>
                <li>Other people's comments on your posts</li>
              </ul>
            </div>
            <div className="form-group" style={{ marginBottom: 14 }}>
              <label style={{ color: 'var(--text-primary)', fontSize: 12, marginBottom: 6, display: 'block' }}>
                Type your username to confirm: <strong>@{userFromToken()?.username || '...'}</strong>
              </label>
              <input
                className="input-field"
                placeholder={`@${userFromToken()?.username || ''}`}
                value={deleteConfirmInput}
                onChange={e => setDeleteConfirmInput(e.target.value)}
                autoComplete="off"
                style={{ borderColor: 'var(--danger)' }}
              />
            </div>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <button
                className="btn"
                style={{
                  background: deleteConfirmInput === `@${userFromToken()?.username}` ? 'var(--danger)' : '#555',
                  color: '#fff', border: 'none',
                  opacity: deleteConfirmInput === `@${userFromToken()?.username}` ? 1 : 0.5,
                  cursor: deleteConfirmInput === `@${userFromToken()?.username}` ? 'pointer' : 'not-allowed',
                }}
                disabled={deleting || deleteConfirmInput !== `@${userFromToken()?.username}`}
                onClick={async () => {
                  setDeleting(true);
                  try {
                    await accountApi.deleteAccount(true);
                    localStorage.clear();
                    window.location.reload();
                  } catch (e: any) {
                    alert('Delete failed: ' + (e.message || 'Unknown error'));
                  } finally {
                    setDeleting(false);
                  }
                }}
              >
                {deleting ? 'Processing...' : 'Delete immediately'}
              </button>
              <button
                className="btn"
                style={{
                  background: '#555', color: '#fff', border: 'none',
                  opacity: deleteConfirmInput === `@${userFromToken()?.username}` ? 1 : 0.5,
                  cursor: deleteConfirmInput === `@${userFromToken()?.username}` ? 'pointer' : 'not-allowed',
                }}
                disabled={deleting || deleteConfirmInput !== `@${userFromToken()?.username}`}
                onClick={async () => {
                  setDeleting(true);
                  try {
                    const result = await accountApi.deleteAccount(false);
                    const delDate = result.deleted_at ? new Date(result.deleted_at).toLocaleDateString() : 'in 30 days';
                    alert(`Account scheduled for deletion on ${delDate}. You can restore by logging back in.`);
                    setShowDeleteModal(false);
                    setDeleteConfirmInput('');
                  } catch (e: any) {
                    alert('Delete failed: ' + (e.message || 'Unknown error'));
                  } finally {
                    setDeleting(false);
                  }
                }}
              >
                Delete in 30 days
              </button>
              <button className="btn" onClick={() => { setShowDeleteModal(false); setDeleteConfirmInput(''); }} disabled={deleting} style={{ marginLeft: 'auto' }}>
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function formatDate(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' });
  } catch { return iso; }
}
