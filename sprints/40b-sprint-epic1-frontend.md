# Sprint 40b: Epic 1 Onboarding — Frontend

**Status:** In Progress
**Epic:** 1 — Onboarding & Account Management
**FRs:** FR-1, FR-1b, FR-2, FR-4
**Depends on:** Sprint 40a (backend complete)
**Kanban cards:** BS-138, BS-139, BS-140, BS-141, BS-143

## Target Scope

Frontend changes for Epic 1 stories. Covers: hCaptcha integration on signup form, email verification code flow, OAuth-only signup with post-OAuth username picking, OAuth error display (no blank screens), and account deletion UI with 30-day grace period + "delete now" option.

## Background Context

The main login/signup flow lives in `LoginFlow.tsx` (461 lines). Current signup calls `/api/auth/signup` directly and expects immediate JWT + refresh_token. The backend (Sprint 40a) changed signup to return `{ status: "pending" }` and added a separate `/api/auth/verify-email` endpoint. New endpoints to wire up:

| Endpoint | Method | Purpose |
|----------|--------|---------|
| `/api/auth/signup` | POST | Now accepts `captcha_token` field, returns `{ status: "pending" }` |
| `/api/auth/verify-email` | POST | Accepts `{ email, code }`, returns `{ access_token, refresh_token }` |
| `/api/auth/oauth-signup/bluesky` | POST | No auth, starts Bluesky OAuth for signup |
| `/api/auth/oauth-signup/mastodon` | POST | No auth, starts Mastodon OAuth for signup |
| `/api/auth/oauth-complete` | POST | Accepts `{ temp_token, username }`, returns `{ access_token, refresh_token }` |
| `/api/account/delete` | POST | Accepts `{ immediate: bool }` |
| `/api/account/restore` | POST | Restores soft-deleted account |

## Required Changes

### 1. hCaptcha Integration (Story 1.0 / 1.1)

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

Add hCaptcha widget to the email-signup form. Use the free tier — site key from env var `VITE_HCAPTCHA_SITE_KEY`.

Changes:
- Import hCaptcha via `<script>` tag (no npm package — avoids dependency bloat) or use the `@hcaptcha/react-hcaptcha` npm package
- Add state: `captchaToken` (string)
- Render `<HCaptcha sitekey={...} onVerify={token => setCaptchaToken(token)} />` on the signup form
- Pass `captcha_token: captchaToken` in the signup body
- Disable submit button until captcha is verified
- Show error if captcha not completed

**File:** `bytescape-frontend/index.html`
- Add hCaptcha script in head if using script approach

### 2. Email Verification Flow (Story 1.1)

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

After signup returns `{ status: "pending" }`:
- New phase: `'verify-email'`
- Show: "Check your email — we sent a 6-digit code to {email}"
- 6-digit code input (6 separate inputs or one text field)
- Submit → `POST /api/auth/verify-email` with `{ email, code }`
- On success → store tokens, set isNewUser, go to setup
- On `TOO_MANY_ATTEMPTS` error → "Too many attempts. Request a new code."
- Resend code button: calls signup again (same captcha reuses or new one)
- On `ACCOUNT_ALREADY_EXISTS` error → navigate to login

### 3. OAuth-Only Signup (Story 1.2)

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

New phase: `'oauth-signup'` — user clicks "Create with Bluesky/Mastodon" on welcome screen

Flow:
1. User selects platform → `POST /api/auth/oauth-signup/{platform}` → receives authorize URL
2. Browser redirects to OAuth provider
3. OAuth callback returns JSON with `{ requires_username: true, temp_token: "..." }`
4. New phase: `'oauth-choose-username'` — input field for username + validation
5. Submit → `POST /api/auth/oauth-complete` with `{ temp_token, username }`
6. On success → tokens, setup phase

Changes:
- Add OAuth provider buttons on welcome/method screens for SIGNUP (currently only for login/link)
- Handle callback response: check for `requires_username` field (distinguishes signup from login callback)
- Add username picker screen with same validation as email signup (2-32 chars, alphanumeric)
- Username availability check: `GET /api/profile/{username}` → 404 means available

### 4. OAuth Error Display (Story 1.3)

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

All OAuth error paths return structured JSON now (`{ error: "CODE", message: "..." }`). The frontend must:
- Display `message` field in the error area, never a blank screen
- Special case: `BLUESKY_TOKEN_EXPIRED` → "Your Bluesky session has expired. Please try again."
- Special case: `INVALID_INSTANCE_URL` → "Not a valid Mastodon instance. Check the URL."
- On Bluesky OAuth failure (not signup): show error on the login screen instead of method screen

**File:** `bytescape-frontend/src/utils/api.ts`
- Ensure `api()` function properly extracts error messages from structured JSON responses
- Add helper: `apiErrorDisplay(error)` → human-readable string

### 5. Account Deletion UI (Story 1.4)

**New file or modify existing:** `bytescape-frontend/src/screens/SettingsScreen.tsx` (or wherever settings live)

Add to settings screen:
- "Delete Account" section with danger styling
- Confirmation dialog listing what gets deleted (posts, follows, media, linked accounts, subscriptions)
- Two options:
  - **[Default] Delete in 30 days** — calls `POST /api/account/delete` with `{ immediate: false }`
  - **[Override] Delete immediately** — calls `POST /api/account/delete` with `{ immediate: true }`
- On soft-delete: show restoration info "Your account will be permanently deleted on {date}. Click here to restore."
- Restore button: calls `POST /api/account/restore`
- On immediate delete: log out immediately, redirect to login screen
- Check account status on login: if `ACCOUNT_DELETED` error → "Your account is scheduled for deletion. Restore?"

### 6. Login Error Handling Improvements

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

Handle new backend error responses from login:
- `ACCOUNT_DELETED` → "This account has been deleted. Would you like to restore it?" + restore button
- `ACCOUNT_PENDING` → "This account hasn't been verified yet. Enter your verification code." → switch to verify-email phase
- `INVALID_CREDENTIALS` → standard error message

## Files to Modify

| File | Change |
|------|--------|
| `src/screens/LoginFlow.tsx` | Add hCaptcha, email verification flow, OAuth-only signup, OAuth error display, login error handling |
| `src/screens/SettingsScreen.tsx` (or wherever account settings are) | Add account deletion UI with soft-delete/restore |
| `src/utils/api.ts` | Add `apiErrorDisplay()` helper, ensure structured errors are parsed |
| `index.html` | Add hCaptcha script (if script approach) |
| `.env` (if exists) | Add `VITE_HCAPTCHA_SITE_KEY=10000000-ffff-ffff-ffff-000000000001` (hCaptcha test key) |
| `package.json` | Add `@hcaptcha/react-hcaptcha` dependency (if npm approach) |

## Boundaries

**Do NOT:**
- Change the existing login-with-email flow (already works)
- Remove the boot sequence (TerminalBoot + welcome screen)
- Touch any screens outside LoginFlow, SettingsScreen
- Build invite code UI
- Build password reset UI
- Change the token storage mechanism (already done in Sprint 3)
- Modify api.ts token refresh logic (already done)
- Implement mCaptcha self-hosting — hCaptcha free tier only

**Use the npm package approach for hCaptcha** — `@hcaptcha/react-hcaptcha` is cleaner than a script tag.

## Verification

```bash
cd bytescape-frontend && npm run build 2>&1 | tail -5
```

**Manual test (run backend first):**
1. Open `http://localhost:1420` → Signup → hCaptcha widget visible
2. Complete captcha → enter email+password → submit → "Check your email" screen
3. Enter verification code → logged in
4. Signup with incomplete captcha → error message
5. Click "Create with Bluesky" on welcome screen → OAuth redirect → pick username → logged in
6. Click login → "Continue with Bluesky" → expired token → error message (not blank)
7. Settings → Delete Account → confirm → "scheduled for deletion" message → restore → logged in again
8. Login with OAuth → structured error on failure (never a blank screen)

## Post-Sprint Handoff

Update ROADMAP.md: add Epic 1 frontend completion to Done.
Move kanban cards BS-138 through BS-143 to Done.
Update sprint-status.yaml: mark epic-1 stories as done.
