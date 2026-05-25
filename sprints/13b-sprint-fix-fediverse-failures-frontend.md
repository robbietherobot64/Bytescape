# Sprint 13b — Frontend: Fix OAuth Success Handling, Error Display

**Target:** `bytescape-frontend/` (frontend-executor sub-agent)

---

## Target Scope

Fix two frontend issues from Sprint 12 user testing:
1. Mastodon/Pixelfed OAuth silent failure (error not displayed properly)
2. OAuth callback success redirect doesn't refresh the UI (user lands on feed with interest picker instead of seeing linked account)

---

## Background Context

### Issue 1: Error display
The `handleFediverseDetect` function catches errors from `fediverseAuthorize` and calls `setFormError(e.message)`. But the error message from the server might be HTML or might not parse correctly. The `api` function in `api.ts` tries to parse the error as JSON, falls back to raw text, but the text might be too long or contain characters that break the display.

### Issue 2: OAuth callback success handling
After the user authorizes on Mastodon, the callback (`/api/auth/mastodon/callback`) redirects to `{frontend_url}/?provider=mastodon&success=true`. This lands on the root URL which renders the main app (FeedLayout), not the AccountsScreen. The AccountsScreen has a useEffect that checks for `?provider=...&success=true`, but it only fires when the AccountsScreen is mounted.

The user sees the feed with the interest picker because:
1. The OAuth callback redirects to `/?provider=mastodon&success=true`
2. The root URL renders the main app
3. The main app (FeedLayout) checks for linked accounts via `accountApi.list()`
4. If the account WAS linked, the feed should show content. But if the account wasn't linked (OAuth failed), the interest picker shows.

**Fix needed**: Handle the OAuth success redirect at the app level (App.tsx or a top-level component), not just in AccountsScreen. When `?provider=...&success=true` is detected, refresh the account list and show a success message.

---

## Required Changes

### 1. Add OAuth success handling at app level

**File:** `src/App.tsx` (or wherever the top-level routing is)

Add a useEffect that checks for OAuth success params on mount:

```tsx
useEffect(() => {
  const params = new URLSearchParams(window.location.search);
  const provider = params.get('provider');
  const success = params.get('success');
  if (provider && success === 'true') {
    // Clear URL params
    window.history.replaceState({}, '', '/');
    // Show success notification
    // Refresh account list
    window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
    // Optionally navigate to AccountsScreen
    // navigate('/accounts'); // if using react-router
  }
}, []);
```

If App.tsx doesn't have routing, add this to the component that renders the main layout. The key is that this needs to fire regardless of which screen is shown.

### 2. Improve error display in AccountsScreen

**File:** `src/screens/AccountsScreen.tsx`

Update `handleFediverseDetect` to sanitize error messages:

```tsx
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
      // Store pending state so we know OAuth was initiated
      sessionStorage.setItem('oauth_pending', 'true');
      sessionStorage.setItem('oauth_method', 'fediverse');
      sessionStorage.setItem('oauth_instance', fedInstance);
      window.location.href = result.auth_url;
    } else if (result.requires_credentials) {
      setFedPlatform(result.platform);
      setFedPlatformDetected(true);
    } else {
      setFormError('Unsupported platform. Try a different instance.');
    }
  } catch (e: any) {
    // Sanitize error message - strip HTML, truncate
    let msg = e.message || 'Failed to detect platform';
    msg = msg.replace(/<[^>]*>/g, '').trim();
    if (msg.length > 200) msg = msg.substring(0, 200) + '...';
    setFormError(msg);
  } finally {
    setSubmitting(false);
  }
};
```

### 3. Add sessionStorage tracking for OAuth pending state

**File:** `src/screens/AccountsScreen.tsx`

Add a useEffect that checks for OAuth pending state on mount (for when the user returns from OAuth):

```tsx
useEffect(() => {
  const params = new URLSearchParams(window.location.search);
  if (params.get('provider') && params.get('success') === 'true') {
    window.history.replaceState({}, '', '/');
    setFormSuccess(`${params.get('provider')} account linked successfully!`);
    loadAccounts();
    window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
  }
  // Also check sessionStorage for pending OAuth
  if (sessionStorage.getItem('oauth_pending') === 'true') {
    sessionStorage.removeItem('oauth_pending');
    sessionStorage.removeItem('oauth_method');
    sessionStorage.removeItem('oauth_instance');
    // The user just returned from OAuth - refresh accounts
    loadAccounts();
  }
}, [loadAccounts]);
```

### 4. Apply same fixes to LoginFlow

**File:** `src/screens/LoginFlow.tsx`

The LoginFlow already has sessionStorage tracking for OAuth pending state. Ensure it handles the success redirect properly:

```tsx
// In the useEffect that handles OAuth callback:
useEffect(() => {
  const params = new URLSearchParams(window.location.search);
  if (params.get('provider') && params.get('success') === 'true') {
    window.history.replaceState({}, '', '/');
    // Continue with setup/onboarding flow
    setPhase('setup');
  }
}, []);
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/App.tsx` (or top-level component) | Add OAuth success redirect handling at app level |
| `src/screens/AccountsScreen.tsx` | Improve error sanitization, add sessionStorage tracking for OAuth pending state, handle success redirect |
| `src/screens/LoginFlow.tsx` | Ensure OAuth success redirect continues with setup flow |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual test sequence
1. **Mastodon OAuth on restrictive instance**: Enter instance that blocks app registration → verify clear error message (not silent failure)
2. **Mastodon OAuth on permissive instance**: Enter instance that allows app registration → verify redirects to OAuth, after authorization returns to app with success message, account appears in list
3. **Lemmy credential**: Enter Lemmy instance → verify shows credential form, after login communities appear in sidebar
4. **Error display**: Enter invalid instance → verify error message is readable (no HTML, not truncated weirdly)

---

## Boundaries

- Do NOT modify the existing Bluesky credential form
- Do NOT modify the CategorySidebar or FeedLayout
- Keep the `bytescape:accountLinked` event dispatch pattern

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "OAuth success redirect handling" as fixed
- Mark "Fediverse error display" as fixed
