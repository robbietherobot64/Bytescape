# Sprint 12b — Frontend: Split Fediverse Login by Platform (OAuth vs Credential)

**Target:** `bytescape-frontend/` (frontend-executor sub-agent)

---

## Target Scope

Fix the unified Fediverse login form from Sprint 11b. Since Mastodon password grant is dead, the frontend must:
1. First detect the platform via new `/api/auth/fediverse/authorize` endpoint
2. For Mastodon/Pixelfed/PieFed: redirect to OAuth URL
3. For Lemmy: show credential form (email + password)

---

## Background Context

### Current state
- **AccountsScreen.tsx** has a unified "Fediverse Account" credential form (instance + email + password) that calls `accountApi.linkWithCredentials({ provider: "fediverse", ... })`
- This fails for Mastodon/Pixelfed because password grant is deprecated
- Lemmy would work if detection actually detected it, but the backend silently falls back to Mastodon (being fixed in Sprint 12a)

### New backend endpoint (Sprint 12a)
- `POST /api/auth/fediverse/authorize` with `{ instance: String }`
- Returns `{ auth_url: string | null, platform: string, requires_credentials: boolean }`
- For Mastodon/Pixelfed: returns `auth_url` with OAuth redirect URL
- For Lemmy: returns `requires_credentials: true`

### Frontend data flow (new)
1. User enters instance URL
2. Frontend calls `/api/auth/fediverse/authorize` to detect platform
3. If `auth_url` returned → redirect to OAuth
4. If `requires_credentials: true` → show credential form (Lemmy)
5. If error → show error message

---

## Required Changes

### 1. Add new API function for Fediverse authorize

**File:** `src/utils/api.ts`

Add to the `accountApi` object (or create a new `fediverseApi`):

```typescript
fediverseAuthorize: (instance: string) =>
  apiJson('/api/auth/fediverse/authorize', {
    method: 'POST',
    body: JSON.stringify({ instance }),
  }),
```

### 2. Replace unified credential form with two-step flow

**File:** `src/screens/AccountsScreen.tsx`

Replace the current Fediverse credential form (instance + email + password) with:

**Step 1: Instance-only form**
```tsx
{addMethod === 'fediverse' && !fedPlatformDetected && (
  <div className="link-form">
    <h3 className="link-form-title">🐘 Link Fediverse Account</h3>
    <p className="link-form-help">
      Enter your instance URL. We'll detect the platform and show the right login method.
    </p>
    <div className="form-group">
      <label>Instance URL</label>
      <input
        className="input-field"
        placeholder="mastodon.social, lemmy.world, etc."
        value={fedInstance}
        onChange={e => setFedInstance(e.target.value)}
        onKeyDown={e => e.key === 'Enter' && handleFediverseDetect()}
      />
    </div>
    <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
      <button className="btn" onClick={handleFediverseDetect} disabled={submitting}>
        {submitting ? 'Detecting...' : 'Continue'}
      </button>
      <button className="btn" onClick={() => { setAddMethod('none'); setFormError(''); setFedInstance(''); }}>
        Cancel
      </button>
    </div>
  </div>
)}
```

**Step 2a: OAuth redirect (Mastodon/Pixelfed/PieFed)**
After detection returns `auth_url`, redirect:
```typescript
const handleFediverseDetect = async () => {
  if (!fedInstance) {
    setFormError('Instance URL is required.');
    return;
  }
  setSubmitting(true);
  setFormError('');
  try {
    const result = await accountApi.fediverseAuthorize(fedInstance);
    if (result.auth_url) {
      // Redirect to OAuth
      window.location.href = result.auth_url;
    } else if (result.requires_credentials) {
      // Show credential form for Lemmy
      setFedPlatform(result.platform);
      setFedPlatformDetected(true);
    } else {
      setFormError('Unsupported platform. Try a different instance.');
    }
  } catch (e: any) {
    setFormError(e.message || 'Failed to detect platform');
  } finally {
    setSubmitting(false);
  }
};
```

**Step 2b: Credential form (Lemmy only)**
```tsx
{addMethod === 'fediverse' && fedPlatformDetected && fedPlatform === 'lemmy' && (
  <div className="link-form">
    <h3 className="link-form-title">🦊 Link Lemmy Account</h3>
    <p className="link-form-help">
      Enter your Lemmy credentials to import your communities.
    </p>
    <div className="form-group">
      <label>Username or Email</label>
      <input
        className="input-field"
        placeholder="your_username or you@example.com"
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
        placeholder="Your Lemmy password"
        value={fedPassword}
        onChange={e => setFedPassword(e.target.value)}
        onKeyDown={e => e.key === 'Enter' && handleFediverseLink()}
      />
    </div>
    <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
      <button className="btn" onClick={handleFediverseLink} disabled={submitting}>
        {submitting ? 'Linking...' : 'Link Account'}
      </button>
      <button className="btn" onClick={() => { setFedPlatformDetected(false); setFedEmail(''); setFedPassword(''); }}>
        Back
      </button>
    </div>
  </div>
)}
```

### 3. Update state variables

**File:** `src/screens/AccountsScreen.tsx`

Add new state:
```typescript
const [fedPlatform, setFedPlatform] = useState('');
const [fedPlatformDetected, setFedPlatformDetected] = useState(false);
```

### 4. Update `handleFediverseLink` for Lemmy

The existing `handleFediverseLink` calls `linkWithCredentials` with `provider: "fediverse"`. This still works for Lemmy since the backend's `"fediverse"` arm handles Lemmy JWT login. No change needed for the Lemmy credential submission — just the detection step is new.

### 5. Update LoginFlow "Other Fediverse" phase

**File:** `src/screens/LoginFlow.tsx`

Apply the same two-step flow to the LoginFlow's "Other Fediverse" phase. Same pattern:
1. Instance-only input → detect platform
2. OAuth redirect or credential form based on result

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Add `fediverseAuthorize` function |
| `src/screens/AccountsScreen.tsx` | Replace unified form with two-step flow (detect → OAuth or credential), add `fedPlatform`/`fedPlatformDetected` state, add `handleFediverseDetect` |
| `src/screens/LoginFlow.tsx` | Apply same two-step flow to "Other Fediverse" phase |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit   # must pass cleanly
```

### Manual test sequence
1. **Mastodon OAuth**: Open Accounts screen, click "Fediverse Account", enter `mastodon.social`, click "Continue" → verify redirects to Mastodon OAuth page
2. **Lemmy credential**: Same with `lemmy.world` → verify shows credential form, enter credentials → verify account linked, communities imported
3. **Pixelfed**: Same with `pixelfed.social` → verify redirects to OAuth
4. **Unknown instance**: Enter an invalid URL → verify clear error message
5. **Back button**: From Lemmy credential form, click "Back" → verify returns to instance input

---

## Boundaries

- Do NOT modify the existing Bluesky credential form
- Do NOT modify the CategorySidebar or FeedLayout
- Keep the `bytescape:accountLinked` event dispatch pattern
- The OAuth callback URL (`/oauth/mastodon/callback`) already works — no changes needed
- Do NOT add any new dependencies

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "Fediverse login UX split by platform" as done
- Mark "Mastodon OAuth flow in frontend" as done
- Mark "Lemmy credential flow in frontend" as done
