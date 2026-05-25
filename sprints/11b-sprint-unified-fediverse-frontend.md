# Sprint 11b — Frontend: Unified Fediverse Account Linking

**Target:** `bytescape-frontend/` (frontend-executor sub-agent)

---

## Target Scope

Replace the Mastodon-OAuth-only UI with a unified credential-based "Add Fediverse Account" form. User enters instance URL + email + password, backend auto-detects the platform. OAuth remains as fallback.

---

## Background Context

### Current state
- **AccountsScreen.tsx** has OAuth-only Mastodon linking (lines 71-85, 197-213): user picks Mastodon, enters instance, clicks "Authorize with Mastodon" → calls `/api/auth/mastodon/authorize?instance=...` → redirects to Mastodon OAuth. This fails on instances that block `POST /api/v1/apps`.
- **No credential form exists for Mastodon** — unlike Bluesky which has both credential (handle + app password) and OAuth options.
- **LoginFlow.tsx** has a placeholder for "Other Fediverse" (lines 141-148) with text "Generic fediverse OAuth is being set up. Email login works in the meantime." — this needs to become a working form.
- **api.ts** already has `accountApi.linkWithCredentials()` (lines 145-147) which accepts `{ provider, identifier, password, instance }` — works for both Bluesky and Mastodon. The backend already handles `provider: "mastodon"` with `instance` parameter.
- **The new backend** (Sprint 11a) adds `provider: "fediverse"` which auto-detects the platform.

### Frontend data flow
1. User enters instance URL + email + password
2. Frontend calls `accountApi.linkWithCredentials({ provider: "fediverse", identifier: email, password, instance })`
3. Backend auto-detects platform, authenticates, imports follows + hashtags
4. Frontend refreshes account list and dispatches `bytescape:accountLinked` event for sidebar refresh

---

## Required Changes

### 1. Add unified "Add Fediverse Account" credential form to AccountsScreen
**File:** `src/screens/AccountsScreen.tsx`

Add new state variables after the existing Bluesky/Mastodon ones (around line 17):

```tsx
// Generic Fediverse credential form
const [fedInstance, setFedInstance] = useState('');
const [fedEmail, setFedEmail] = useState('');
const [fedPassword, setFedPassword] = useState('');
```

Add a new linking handler (alongside `handleBlueskyLink` and before `handleMastodonOAuth`):

```tsx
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
    setFormSuccess(`Linked @${result.external_username}`);
    setFedInstance('');
    setFedEmail('');
    setFedPassword('');
    setAddMethod('none');
    try { await accountApi.refreshFollows(); } catch {}
    loadAccounts();
    window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
  } catch (e: any) {
    setFormError(e.message || 'Failed to link account');
  } finally {
    setSubmitting(false);
  }
};
```

### 2. Replace the Mastodon OAuth card with a "Fediverse Account" card
**File:** `src/screens/AccountsScreen.tsx` (around lines 163-169)

Replace the Mastodon link card:
```
// BEFORE (line 163-169):
<div className="link-card" onClick={() => setAddMethod('mastodon')}>
  <span className="link-card-icon">🐘</span>
  <div className="link-card-info">
    <span className="link-card-title">Mastodon</span>
    <span className="link-card-desc">Link via OAuth authorization</span>
  </div>
</div>
```

```
// AFTER:
<div className="link-card" onClick={() => setAddMethod('fediverse')}>
  <span className="link-card-icon">🐘</span>
  <div className="link-card-info">
    <span className="link-card-title">Fediverse Account</span>
    <span className="link-card-desc">Mastodon, Pixelfed, Lemmy — auto-detected</span>
  </div>
</div>
```

### 3. Add credential form for the Fediverse flow
**File:** `src/screens/AccountsScreen.tsx` (replacing the old Mastodon OAuth form at lines 197-213)

```tsx
{addMethod === 'fediverse' && (
  <div className="link-form">
    <h3 className="link-form-title">🐘 Link Fediverse Account</h3>
    <p className="link-form-help">
      Enter your instance URL and login credentials. The platform will be auto-detected.
    </p>
    <div className="form-group">
      <label>Instance URL</label>
      <input
        className="input-field"
        placeholder="mastodon.social or lemmy.world"
        value={fedInstance}
        onChange={e => setFedInstance(e.target.value)}
        onKeyDown={e => e.key === 'Enter' && handleFediverseLink()}
      />
    </div>
    <div className="form-group">
      <label>Email</label>
      <input
        className="input-field"
        type="email"
        placeholder="you@example.com"
        value={fedEmail}
        onChange={e => setFedEmail(e.target.value)}
        onKeyDown={e => e.key === 'Enter' && handleFediverseLink()}
      />
    </div>
    <div className="form-group">
      <label>Password</label>
      <input
        className="input-field"
        type="password"
        placeholder="Your instance password"
        value={fedPassword}
        onChange={e => setFedPassword(e.target.value)}
        onKeyDown={e => e.key === 'Enter' && handleFediverseLink()}
      />
    </div>
    <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
      <button className="btn" onClick={handleFediverseLink} disabled={submitting}>
        {submitting ? 'Linking...' : 'Link Account'}
      </button>
      <button className="btn" onClick={() => { setAddMethod('none'); setFormError(''); setFedInstance(''); setFedEmail(''); setFedPassword(''); }}>
        Cancel
      </button>
    </div>
  </div>
)}
```

**Remove the old Mastodon OAuth form** (lines 197-213 in the original, or equivalent block that renders when `addMethod === 'mastodon'`).

### 4. Update `AddMethod` type
**File:** `src/screens/AccountsScreen.tsx` (line 4)

```tsx
// BEFORE:
type AddMethod = 'none' | 'bluesky' | 'mastodon';
// AFTER:
type AddMethod = 'none' | 'bluesky' | 'fediverse';
```

### 5. Add `accountApi.refreshFollows()` to support Mastodon
The existing `refreshFollows` API call (line 152 in api.ts):
```tsx
refreshFollows: () => apiRaw('/api/accounts/refresh-follows', { method: 'POST' }),
```

This currently only refreshes Bluesky follows (the backend only handles Bluesky). Sprint 11a will add Mastodon support to this endpoint — the frontend just needs to ensure it's called after a Fediverse link, which the code above already does.

### 6. Update LoginFlow "Other Fediverse" phase
**File:** `src/screens/LoginFlow.tsx` (lines 141-148)

Replace the placeholder with a working credential form:

```tsx
// BEFORE (placeholder):
// "Other Fediverse" phase — shows "Generic fediverse OAuth is being set up..."

// AFTER:
{phase === 'fediverse' && (
  <div className="onboarding-form">
    <h2>Link Your Fediverse Account</h2>
    <p>Connect your Mastodon, Pixelfed, or Lemmy account.</p>
    <input
      className="input-field"
      placeholder="Instance URL (e.g., mastodon.social)"
      value={fedInstance}
      onChange={e => setFedInstance(e.target.value)}
    />
    <input
      className="input-field"
      type="email"
      placeholder="Email"
      value={fedEmail}
      onChange={e => setFedEmail(e.target.value)}
    />
    <input
      className="input-field"
      type="password"
      placeholder="Password"
      value={fedPassword}
      onChange={e => setFedPassword(e.target.value)}
    />
    <button className="btn" onClick={handleFediverseLink} disabled={submitting}>
      {submitting ? 'Linking...' : 'Link Account'}
    </button>
  </div>
)}
```

But note: `handleFediverseLink` here would need to either:
a. Import or duplicate the logic from AccountsScreen
b. Or call a shared function

The simplest approach: LoginFlow already has access to `accountApi` (via `useApi` or import). Add the same state and handler. Since this is a separate screen from AccountsScreen, there's no code sharing needed — each screen has its own copy of the form logic.

### 7. Update the `oauthApi` to remove Mastodon OAuth
The `mastodonAuthorize` and `mastodonCheck` functions in `api.ts` (lines 136-143) can be kept but won't be called from the UI anymore (the UI now uses credential-based linking). Keep them for backward compatibility in case the OAuth callback is still triggered from an existing authorization.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/screens/AccountsScreen.tsx` | Add `fedInstance/Email/Password` state, `handleFediverseLink`, replace Mastodon OAuth card with Fediverse card, replace OAuth form with credential form, update `AddMethod` type |
| `src/screens/LoginFlow.tsx` | Replace "Other Fediverse" placeholder with working credential form |
| `src/utils/api.ts` | No changes needed — `linkWithCredentials` already supports `instance` parameter |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit   # must pass cleanly
```

### Manual test sequence
1. **Link Mastodon**: Open Accounts screen, click "Fediverse Account", enter `mastodon.social` + email + password, click "Link Account" → verify success message, account appears in list, following/followed hashtags populate sidebar
2. **Link Lemmy**: Same with `lemmy.world` + email + password → verify communities appear in Feeds section
3. **Link Pixelfed**: Same with `pixelfed.social` → verify it works (uses Mastodon API path)
4. **Unlink**: Click UNLINK on a linked account → verify it's removed from list and sidebar subscriptions cleared
5. **Bluesky still works**: Verify the existing Bluesky credential form still functions correctly (no regressions)

---

## Boundaries

- Do NOT modify the existing Bluesky credential form (it works)
- Do NOT add OAuth flow for Fediverse — credential-based only for now
- Do NOT modify the CategorySidebar or FeedLayout (subscription display already works)
- Do NOT add auto-refresh or polling for follows
- Keep the `bytescape:accountLinked` event dispatch pattern consistent with Bluesky flow
- The "Chat" tab and SocialPanel are out of scope

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "Mastodon credential linking in frontend" as done
- Mark "Unified Fediverse account link form" as done
- Mark "Platform auto-detection UX" as done
