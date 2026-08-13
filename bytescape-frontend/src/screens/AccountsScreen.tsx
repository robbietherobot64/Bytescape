/**
 * AccountsScreen — the authenticated user's identity & security surface
 * (accounts spec, FR-27 / FR-14 / FR-30).
 *
 * Dual-PDS rendering (AD-01b): one screen, two identity cards.
 *   - Bytescape-hosted (`did:web`): invite code, signing key, password change,
 *     link-Bluesky-for-cross-post flow.
 *   - Bluesky-hosted (`did:plc`): read-only identity + "this is your Bluesky
 *     account" note; no password, no invite code.
 *
 * Loads GET /api/accounts/me. Security/data actions wire to the real v2
 * endpoints (PATCH /api/accounts/password, DELETE /api/accounts/link/bluesky,
 * GET /api/accounts/export, DELETE /api/auth/account). Zero PDS write paths
 * for the screen's own chrome — the screen is a management surface.
 */
import { useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  fetchAccountInfo,
  changePassword,
  unlinkBluesky,
  resendVerification,
  exportAccountData,
  deleteAccount,
  startBlueskyAuth,
  clearTokens,
  type AccountInfo,
} from "../lib/api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { showToast } from "../components/shared/Toast";

/** "bluesky" is the linked-account provider string used app-wide (FR-14). */
const BLUESKY_PROVIDER = "bluesky";

/** Truncate a long DID / signing key for compact display, keep it selectable. */
function truncate(value: string | null | undefined, head = 24, tail = 6): string {
  if (!value) return "—";
  if (value.length <= head + tail + 1) return value;
  return `${value.slice(0, head)}…${value.slice(-tail)}`;
}

function formatJoined(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString(undefined, { month: "short", year: "numeric" });
}

// ── Identity field row ───────────────────────────────────────────────

function IdentityField({ label, value, mono = true }: { label: string; value: React.ReactNode; mono?: boolean }) {
  return (
    <div className="accounts-field">
      <span className="accounts-field-label">{label}</span>
      <span className={`accounts-field-value${mono ? " accounts-field-value-mono" : ""}`}>{value}</span>
    </div>
  );
}

// ── Identity card (dual-PDS) ─────────────────────────────────────────

function AccountIdentityCard({ info }: { info: AccountInfo }) {
  const isBytescape = info.user_type === "bytescape";
  const invite = info.invite_code;

  return (
    <section className="accounts-card" aria-label="Identity">
      <h2 className="accounts-card-title">{isBytescape ? "📦 Bytescape Home" : "🦋 Bluesky Account"}</h2>
      <div className="accounts-fields">
        <IdentityField label="Handle" value={`@${info.handle}`} />
        <IdentityField label="DID" value={info.did ?? "—"} />
        {!isBytescape && <IdentityField label="PDS" value={info.pds_endpoint ?? "bsky.social"} />}
        <IdentityField
          label="Email"
          value={
            <>
              {info.email ?? "—"}{" "}
              {isBytescape && (
                info.email_verified ? <span className="accounts-badge verified">✅ Verified</span> : <span className="accounts-badge unverified">⚠️ Unverified</span>
              )}
              {!isBytescape && <span className="accounts-badge muted">managed via Bluesky</span>}
            </>
          }
          mono={false}
        />
        <IdentityField label="Joined" value={formatJoined(info.created_at)} />
      </div>

      {isBytescape && (
        <>
          {invite && (
            <div className="accounts-subsection">
              <div className="accounts-subsection-label">Invite Code</div>
              <IdentityField label="Code" value={invite.code} />
              <IdentityField label="Uses" value={`${invite.remaining} of ${invite.max_uses} remaining`} />
            </div>
          )}
          {info.signing_key_fingerprint && (
            <div className="accounts-subsection">
              <div className="accounts-subsection-label">Signing Key</div>
              <IdentityField label="Public" value={truncate(info.signing_key_fingerprint)} />
            </div>
          )}
        </>
      )}
    </section>
  );
}

// ── Linked accounts card (cross-post, FR-14) ─────────────────────────

function LinkedAccountsCard({
  info,
  linking,
  onLink,
  onUnlink,
}: {
  info: AccountInfo;
  linking: boolean;
  onLink: () => void;
  onUnlink: () => void;
}) {
  const isBytescape = info.user_type === "bytescape";
  const bluesky = info.linked_accounts.find((a) => a.provider === BLUESKY_PROVIDER);

  // Bluesky-hosted users ARE a Bluesky account — no link/unlink actions.
  if (!isBytescape) {
    return (
      <section className="accounts-card" aria-label="Linked accounts">
        <h2 className="accounts-card-title">🔗 Linked Accounts</h2>
        <p className="accounts-card-desc">
          ✅ This is your Bluesky account. You can cross-post to Bluesky from
          Bytescape. To disconnect, delete your Bytescape account below — your
          Bluesky account will not be affected.
        </p>
      </section>
    );
  }

  if (bluesky) {
    return (
      <section className="accounts-card" aria-label="Linked accounts">
        <h2 className="accounts-card-title">🔗 Linked Accounts</h2>
        <div className="accounts-link-row">
          <div className="accounts-link-identity">
            <span className="accounts-link-provider">🦋 Bluesky</span>
            <span className="accounts-link-handle">{bluesky.external_username ?? truncate(bluesky.external_id)}</span>
            <span className="accounts-link-did">{truncate(bluesky.external_id)}</span>
          </div>
          <div className="accounts-link-status">
            {bluesky.can_crosspost ? "✅ Linked for cross-post" : "⚠️ Token unavailable"}
          </div>
        </div>
        <button className="accounts-btn danger-outline" onClick={onUnlink}>Unlink</button>
      </section>
    );
  }

  return (
    <section className="accounts-card" aria-label="Linked accounts">
      <h2 className="accounts-card-title">🔗 Linked Accounts</h2>
      <p className="accounts-card-desc">
        Connect your Bluesky account to cross-post your Bytescape posts to
        Bluesky.
      </p>
      <button className="accounts-btn primary" onClick={onLink} disabled={linking}>
        {linking ? "Connecting to Bluesky…" : "🦋 Connect Bluesky"}
      </button>
    </section>
  );
}

// ── Security card (password + email verification) ────────────────────

function SecurityCard({ info, onResend, resentAt }: {
  info: AccountInfo;
  onResend: () => void;
  resentAt: number | null;
}) {
  const isBytescape = info.user_type === "bytescape";
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showCurrent, setShowCurrent] = useState(false);
  const [showNext, setShowNext] = useState(false);

  const justSent = resentAt !== null && Date.now() - resentAt < 30_000;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!current) return setError("Current password is required.");
    if (next.length < 8) return setError("New password must be at least 8 characters.");
    if (next !== confirm) return setError("New passwords don't match.");
    setBusy(true);
    try {
      await changePassword(current, next);
      showToast("Password updated");
      setCurrent(""); setNext(""); setConfirm("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Password change failed.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="accounts-card" aria-label="Security">
      <h2 className="accounts-card-title">🔒 Security</h2>

      {isBytescape ? (
        <form className="accounts-form" onSubmit={submit}>
          <label className="accounts-input-row">
            <span>Current password</span>
            <span className="accounts-input-wrap">
              <input type={showCurrent ? "text" : "password"} value={current} onChange={(e) => setCurrent(e.target.value)} />
              <button type="button" className="accounts-eye" onClick={() => setShowCurrent((v) => !v)} aria-label="Toggle current password visibility">{showCurrent ? "🙈" : "👁"}</button>
            </span>
          </label>
          <label className="accounts-input-row">
            <span>New password</span>
            <span className="accounts-input-wrap">
              <input type={showNext ? "text" : "password"} value={next} onChange={(e) => setNext(e.target.value)} />
              <button type="button" className="accounts-eye" onClick={() => setShowNext((v) => !v)} aria-label="Toggle new password visibility">{showNext ? "🙈" : "👁"}</button>
            </span>
          </label>
          <label className="accounts-input-row">
            <span>Confirm new password</span>
            <input type={showNext ? "text" : "password"} value={confirm} onChange={(e) => setConfirm(e.target.value)} />
          </label>
          {error && <p className="accounts-error">{error}</p>}
          <button className="accounts-btn primary" type="submit" disabled={busy}>
            {busy ? "Updating…" : "› Update Password"}
          </button>
        </form>
      ) : (
        <p className="accounts-card-desc">Password is managed by Bluesky (OAuth sign-in).</p>
      )}

      <div className="accounts-subsection">
        <div className="accounts-subsection-label">Email Verification</div>
        <p className="accounts-card-desc">
          {info.email ?? "No email on file."}{" "}
          {isBytescape ? (
            info.email_verified
              ? <span className="accounts-badge verified">✅ Verified</span>
              : (
                <>
                  <span className="accounts-badge unverified">⚠️ Unverified</span>
                  {info.email && (
                    <button
                      className="accounts-btn subtle"
                      onClick={onResend}
                      disabled={justSent}
                    >
                      {justSent ? "✓ Sent!" : "Resend Verification"}
                    </button>
                  )}
                </>
              )
          ) : (
            <span className="accounts-badge muted">managed via Bluesky</span>
          )}
        </p>
      </div>
    </section>
  );
}

// ── Data export card ─────────────────────────────────────────────────

function DataCard({ handle }: { handle: string }) {
  const [busy, setBusy] = useState(false);

  const doExport = async () => {
    setBusy(true);
    try {
      const data = await exportAccountData();
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `bytescape-export-${handle}.json`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast("Export downloaded");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Export failed", "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="accounts-card" aria-label="Data">
      <h2 className="accounts-card-title">📦 Data</h2>
      <p className="accounts-card-desc">
        Export all your data — profile, posts, imported archives, follows,
        likes, and import history — in a machine-readable JSON file.
      </p>
      <button className="accounts-btn primary" onClick={doExport} disabled={busy}>
        {busy ? "Preparing export…" : "📦 Export My Data"}
      </button>
    </section>
  );
}

// ── Danger zone (account deletion) ───────────────────────────────────

function DangerZone({ info }: { info: AccountInfo }) {
  const isBytescape = info.user_type === "bytescape";
  const [open, setOpen] = useState(false);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const confirmDelete = async () => {
    setError(null);
    setBusy(true);
    try {
      await deleteAccount(isBytescape ? password || undefined : undefined);
      clearTokens();
      showToast("Account deleted");
      window.location.href = "/";
    } catch (err) {
      setError(err instanceof Error ? err.message : "Account deletion failed.");
      setBusy(false);
    }
  };

  return (
    <section className="accounts-card accounts-danger" role="region" aria-label="Danger zone — destructive actions">
      <h2 className="accounts-card-title">⚠️ Danger Zone</h2>
      <p className="accounts-card-desc">
        Permanently delete your account and all associated data. This cannot be
        undone.
      </p>
      <button className="accounts-btn danger" onClick={() => setOpen(true)}>🔴 Delete My Account</button>

      {open && (
        <div className="accounts-modal-overlay" onClick={() => !busy && setOpen(false)}>
          <div
            className="accounts-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="accounts-delete-title"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 id="accounts-delete-title" className="accounts-modal-title">Delete Account</h3>
            {isBytescape ? (
              <div className="accounts-cascade">
                <p>Deleting your account will permanently destroy:</p>
                <ul>
                  <li>Your PDS repository ({info.did ?? "did:web"}) — all posts, likes, follows, and records</li>
                  <li>Your imported archives (Facebook, Instagram, Threads)</li>
                  <li>Your profile customization — widget layout, themes, custom CSS</li>
                  {info.invite_code && <li>Your invite code ({info.invite_code.code})</li>}
                  <li>Your wall posts, visitor data, and notification history</li>
                </ul>
                <p className="accounts-cascade-em">This action cannot be undone.</p>
              </div>
            ) : (
              <div className="accounts-cascade">
                <p>Deleting your Bytescape account will:</p>
                <ul>
                  <li>Remove your Bytescape profile and customization</li>
                  <li>Delete your imported archives</li>
                  <li>Unlink your Bluesky account — cross-posting disabled</li>
                  <li>Delete your wall posts and visitor data</li>
                </ul>
                <p className="accounts-cascade-em">
                  Your Bluesky account (@{info.handle}) will NOT be affected.
                </p>
              </div>
            )}

            {isBytescape && (
              <label className="accounts-input-row">
                <span>Enter your password to confirm</span>
                <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoFocus />
              </label>
            )}

            {error && <p className="accounts-error">{error}</p>}

            <div className="accounts-modal-actions">
              <button className="accounts-btn subtle" onClick={() => setOpen(false)} disabled={busy}>Cancel</button>
              <button
                className="accounts-btn danger"
                onClick={confirmDelete}
                disabled={busy || (isBytescape && !password)}
              >
                {busy ? "Deleting…" : "Delete Forever"}
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

// ── Screen shell ─────────────────────────────────────────────────────

export function AccountsScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [info, setInfo] = useState<AccountInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [linking, setLinking] = useState(false);
  const [resentAt, setResentAt] = useState<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setInfo(await fetchAccountInfo());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load account info.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleLink = async () => {
    setLinking(true);
    try {
      const { authorization_url } = await startBlueskyAuth("/accounts");
      window.location.href = authorization_url;
    } catch (err) {
      setLinking(false);
      showToast(err instanceof Error ? err.message : "Failed to start Bluesky link", "error");
    }
  };

  const handleUnlink = async () => {
    try {
      await unlinkBluesky();
      showToast("Bluesky account unlinked");
      document.dispatchEvent(new CustomEvent("bytescape:accountLinked", { detail: null }));
      await load();
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Unlink failed", "error");
    }
  };

  const handleResend = async () => {
    if (!info?.email) return;
    try {
      await resendVerification(info.email);
      setResentAt(Date.now());
      showToast("Verification email sent");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to resend verification", "error");
    }
  };

  if (loading) {
    return (
      <div className="settings-screen">
        <div className="accounts-shell">
          <div className="skeleton accounts-skel" />
          <div className="skeleton accounts-skel" />
          <div className="skeleton accounts-skel" />
        </div>
      </div>
    );
  }

  if (error || !info) {
    return (
      <div className="settings-screen">
        <div className="feed-empty">
          <div className="fe-icon">⚠️</div>
          <div className="fe-title">Account info unavailable</div>
          <div className="fe-desc">{error ?? "Failed to load account info."}</div>
          <button className="fe-retry" onClick={load}>Retry</button>
        </div>
      </div>
    );
  }

  return (
    <>
      <TabBar activeTab="accounts" onTabChange={() => {}} />
      <div className="settings-screen">
        <div className="accounts-shell">
          <header className="accounts-header">
            <button className="accounts-back" onClick={() => navigate(userHandle ? `/@${userHandle}` : "/")} aria-label="Back">← Back</button>
            <h1 className="accounts-title">ACCOUNTS</h1>
          </header>
          <AccountIdentityCard info={info} />
          <LinkedAccountsCard info={info} linking={linking} onLink={handleLink} onUnlink={handleUnlink} />
          <SecurityCard info={info} onResend={handleResend} resentAt={resentAt} />
          <DataCard handle={info.handle} />
          <DangerZone info={info} />
        </div>
      </div>
      <MobileNav />
    </>
  );
}
