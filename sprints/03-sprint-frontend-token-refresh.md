# Sprint 3: Frontend Token Refresh Handling

**Sprint Number:** 3
**Target:** `bytescape-frontend/src/utils/api.ts`, `bytescape-frontend/src/utils/auth.ts` (or equivalent)
**Agent:** frontend-executor
**Date:** 2026-06-01

---

## Background Context

Sprint 1 changed the auth system to use short-lived access tokens (15 min) with refresh token rotation. The backend is done, but the frontend still uses `localStorage.getItem('bytescape_token')` which only stores the old single-token format. Users get logged out after 15 minutes.

### Current State

- `POST /api/auth/signup` now returns: `{ access_token, refresh_token, expires_in, token_type, user: {...} }`
- `POST /api/auth/login` now returns: `{ access_token, refresh_token, expires_in, token_type, user: {...} }`
- `POST /api/auth/refresh` accepts: `{ refresh_token }` and returns a new `{ access_token, refresh_token, expires_in }`
- Frontend stores token as `bytescape_token` in localStorage — only one key

### What needs to happen

1. Store both `access_token` and `refresh_token` from login/signup responses
2. Attach `access_token` to API requests (already done — `bytescape_token` IS the access token, just rename for clarity)
3. Detect 401 responses
4. Attempt token refresh using stored `refresh_token`
5. Retry the original request with new `access_token`
6. Store the new token pair

---

## Required Changes

### 1. Update `api.ts` — token storage

Current:
```ts
const t = localStorage.getItem('bytescape_token');
if (t) h['Authorization'] = `Bearer ${t}`;
```

The backend returns `access_token` in the response. After Sprint 1, login/signup returns both tokens. We need to:
- Store `refresh_token` in `localStorage`
- Send `access_token` as Authorization header
- On 401 from any request, attempt refresh and retry

### 2. Add token refresh logic

Add a `refreshToken()` function:
```ts
async function refreshAccessToken(): Promise<string | null> {
  const refresh = localStorage.getItem('bytescape_refresh_token');
  if (!refresh) return null;
  try {
    const res = await fetch(`${API}/api/auth/refresh`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refresh_token: refresh }),
    });
    if (!res.ok) return null;
    const data = await res.json();
    localStorage.setItem('bytescape_token', data.access_token);
    localStorage.setItem('bytescape_refresh_token', data.refresh_token);
    return data.access_token;
  } catch {
    return null;
  }
}
```

### 3. Update `api()` function for auto-refresh

```ts
export async function api<T>(path: string, opts?: RequestInit): Promise<T> {
  const h: Record<string, string> = { 'Content-Type': 'application/json' };
  const t = localStorage.getItem('bytescape_token');
  if (t) h['Authorization'] = `Bearer ${t}`;
  let res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
  
  // Auto-refresh on 401
  if (res.status === 401) {
    const newToken = await refreshAccessToken();
    if (newToken) {
      h['Authorization'] = `Bearer ${newToken}`;
      res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
    }
  }
  
  if (!res.ok) {
    let msg = await res.text();
    try { const j = JSON.parse(msg); msg = j.message || j.error || msg; } catch {}
    throw new Error(msg);
  }
  if (res.headers.get('content-type')?.includes('application/json')) {
    return res.json();
  }
  return res.text() as any;
}
```

### 4. Update `setToken` to store both tokens

```ts
export function setTokens(access: string, refresh: string) {
  localStorage.setItem('bytescape_token', access);
  localStorage.setItem('bytescape_refresh_token', refresh);
}
```

Keep `getToken()` and `clearToken()` but also clear the refresh token:
```ts
export function clearToken() {
  localStorage.removeItem('bytescape_token');
  localStorage.removeItem('bytescape_refresh_token');
}
```

### 5. Update login/signup callers

Find every place that stores the token after login/signup and update to use `setTokens(data.access_token, data.refresh_token)` instead of `setToken(data.access_token)`.

Check these files for token storage:
- LoginForm or LoginFlow components
- Signup form
- Google OAuth callback

---

## Files to Modify

| File | Change |
|------|--------|
| `src/utils/api.ts` | Add `refreshAccessToken()`, update `api()` auto-refresh, update `setToken` → `setTokens`, `clearToken` clears both |
| Login/signup components | Update to call `setTokens(data.access_token, data.refresh_token)` |
| Google OAuth callback | Update to call `setTokens(data.access_token, data.refresh_token)` |

---

## Verification

```bash
cd bytescape-frontend && npx tsc --noEmit
cd bytescape-frontend && npm run build
```

Manual test:
1. Log in → check localStorage has `bytescape_refresh_token`
2. Wait 15 minutes or manually set `bytescape_token` to expired
3. Make any API call → should auto-refresh and succeed
4. Check console — no 401 errors on subsequent requests

---

## Boundaries

**Do NOT:**
- Change the API response format (backend stays the same)
- Add any new dependencies (no axios, no libraries)
- Modify the `apiRaw()` function in the same way (it's for raw responses)
- Change any component UI or visual behavior

---

## Post-Sprint Handoff

After sprint, update ROADMAP.md Known Issues:
- "Frontend token refresh" → Fixed
- Frontend no longer logs out at 15 min