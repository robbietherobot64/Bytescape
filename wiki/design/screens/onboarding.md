# Screen Spec: Onboarding / Login (v2)

**Status:** Draft
**Date:** 2026-08-12
**Route:** `/login`, `/signup`, `/onboarding` (wizard)
**Salvage:** MEDIUM — v2 dual-PDS auth changes the login/signup flow; onboarding wizard concept kept, content reworked
**Satisfies:** FR-27 (Authentication — Bluesky OAuth + Native Signups), FR-30 (Native PDS-Hosted Signups), FR-4 (Social Graph Reconstruction — onboarding entry point), FR-10 (Feed — interests bootstrap)

---

## 1. Overview

The onboarding flow serves two entry paths that converge into one experience:

1. **Bluesky OAuth** — existing Bluesky users sign in with their AT Protocol identity. Zero-friction: one OAuth redirect, they're in.
2. **Native signup** — users without a Bluesky account create a Bytescape-hosted identity (`did:web`). Email + password + username.

Both paths lead to the same onboarding wizard: interests selection, optional archive import, optional friend discovery. The wizard is skippable — users land on the feed regardless.

### 1.1 Dual PDS auth model (AD-01b)

| | Bytescape-hosted (`did:web`) | Bluesky-hosted (`did:plc`) |
|---|---|---|
| Signup | Email + password + username → server creates `did:web:{handle}.bytescape.social`, manages signing key | OAuth redirect to bsky.social → DPoP + PKCE → DID returned |
| Login | Email + password → JWT issued | OAuth redirect → same flow |
| Identity created | `did:web` + PDS repo on Bytescape PDS | Uses existing bsky.social PDS |
| Invite gating | Required during early access (AD-13) | No invite needed (they already have a PDS) |
| Password recovery | Email-based reset | N/A (Bluesky handles their auth) |

### 1.2 What changed vs. v1

- v1 had a single OAuth path (Bluesky). v2 adds native email/password signup.
- v1's onboarding wizard focused on interests + import. v2 adds friend discovery (FR-4) as a wizard step.
- v1 stored onboarding completion in localStorage. v2 stores in the app DB (`users.onboarding_completed`).
- Invite code validation is new (AD-13).
- Login/signup share a screen with a tab toggle, not separate routes.

---

## 2. v1 Salvage Assessment

| Component | Verdict | Rationale |
|---|---|---|
| Login screen layout | **REFINE** | Keep the centered card + retro aesthetic; add native login form alongside OAuth button |
| OAuth flow wiring | **KEEP** | Bluesky OAuth with DPoP + PKCE — unchanged |
| Onboarding wizard shell | **REFINE** | Multi-step wizard concept kept; steps reworked for dual-PDS |
| Interest picker (onboarding variant) | **KEEP** | Same static categories + manual entry as profile's picker |
| Import prompt step | **KEEP** | "Upload your archive" prompt with ZIP upload |
| LocalStorage completion flag | **REWORK** | Move to app DB (`users.onboarding_completed`) |

---

## 3. Layout

### 3.1 Login / Signup screen

A single screen with two tabs: **Sign In** and **Create Account**. Centered card, retro aesthetic, dark background.

```
┌────────────────────────────────────────────────────────────┐
│                                                            │
│                    ┌─ BYTESCAPE ──────────────────┐        │
│                    │                              │        │
│                    │  ╔══════════════════════════╗ │        │
│                    │  ║  [Sign In] [Create Acct] ║ │        │
│                    │  ╠══════════════════════════╣ │        │
│                    │  ║                          ║ │        │
│                    │  ║  > Sign in with Bluesky   ║ │        │
│                    │  ║  [🦋 Continue w/ Bluesky] ║ │        │
│                    │  ║                          ║ │        │
│                    │  ║  ─── or ───              ║ │        │
│                    │  ║                          ║ │        │
│                    │  ║  Email: [____________]   ║ │        │
│                    │  ║  Pass:  [____________]   ║ │        │
│                    │  ║                          ║ │        │
│                    │  ║  [> SIGN IN]             ║ │        │
│                    │  ║                          ║ │        │
│                    │  ║  Invite code: [______]   ║ │        │
│                    │  ║  (native signups only)   ║ │        │
│                    │  ║                          ║ │        │
│                    │  ╚══════════════════════════╝ │        │
│                    │                              │        │
│                    │  No account? [Create one]    │        │
│                    └──────────────────────────────┘        │
│                                                            │
└────────────────────────────────────────────────────────────┘
```

**Sign In tab:**
- `🦋 Continue with Bluesky` — primary CTA, full-width, triggers OAuth redirect
- `─── or ───` divider
- Email + Password fields
- `> SIGN IN` button
- "Forgot password?" link (native accounts only)
- "No account? Create one" switches to the Create Account tab

**Create Account tab:**
- `🦋 Continue with Bluesky` — same CTA (OAuth creates the account if none exists)
- `─── or ───` divider
- Email + Username + Password + Confirm Password fields
- Invite code field (required during early access — AD-13; hidden when invite gating is lifted)
- `> CREATE ACCOUNT` button
- "Already have an account? Sign in" switches back

### 3.2 Onboarding wizard (post-login)

Three steps, skippable. Shown after first login if `onboarding_completed = false`.

```
┌────────────────────────────────────────────────────────────┐
│  STEP 1/3: Pick your interests           [Skip →]         │
│                                                            │
│  ┌─ What are you into? ──────────────────────────────┐    │
│  │                                                    │    │
│  │  🎵 Music        🎮 Gaming        📚 Books         │    │
│  │  [Rock] [Jazz]   [RPG] [FPS]     [Sci-fi] [Fant]  │    │
│  │  [Techno]…       [Retro]…        [Non-fic]…       │    │
│  │                                                    │    │
│  │  🎬 Film & TV    🏃 Sports        🍜 Food          │    │
│  │  [Anime] [Horror] [Cycling]…     [Cooking] [Coffee]│    │
│  │  [Documentary]…  [Climbing]…     [Vegan]…          │    │
│  │                                                    │    │
│  │  [type your own…] [Add]                           │    │
│  │                                                    │    │
│  │  Selected (5/20): [🎸 Rock ×] [🎮 RPG ×] …        │    │
│  └────────────────────────────────────────────────────┘    │
│                                                            │
│                                    [> NEXT: FIND FRIENDS]  │
└────────────────────────────────────────────────────────────┘
```

**Step 1 — Interests:**
- Same picker as the profile InterestWidget (static categories + manual entry)
- Selection bootstraps hashtag subscriptions (v1 behavior)
- "Skip" → jump to feed

**Step 2 — Find Friends:**

```
┌────────────────────────────────────────────────────────────┐
│  STEP 2/3: Find your friends             [Skip →]         │
│                                                            │
│  ┌─ Where are your friends? ─────────────────────────┐    │
│  │                                                    │    │
│  │  📦 Upload a Facebook archive to find friends      │    │
│  │     [Choose ZIP file…]                             │    │
│  │                                                    │    │
│  │  📦 Upload an Instagram archive                    │    │
│  │     [Choose ZIP file…]                             │    │
│  │                                                    │    │
│  │  ─── or browse matches from your Bluesky follows ──│    │
│  │                                                    │    │
│  │  ☑ @mika  [⇄ mutual]        [Following ✓]         │    │
│  │  ☑ @jon                      [Follow]             │    │
│  │  ☐ @sarah  [🌐 external]    [Follow]              │    │
│  │                                                    │    │
│  │  [> FOLLOW SELECTED (2)]                           │    │
│  └────────────────────────────────────────────────────┘    │
│                                                            │
│                            [< BACK]  [> NEXT: GO TO FEED]  │
└────────────────────────────────────────────────────────────┘
```

- Archive upload triggers the import pipeline (FR-1/FR-2) — progress shown inline
- Bluesky-hosted users see their existing follows for quick-follow
- Matched contacts from archives shown with confidence badges (FR-4)
- "Follow Selected" does batch follow

**Step 3 — Ready:**

```
┌────────────────────────────────────────────────────────────┐
│  STEP 3/3: You're all set!                                 │
│                                                            │
│  ┌────────────────────────────────────────────────────┐    │
│  │                                                    │    │
│  │  Welcome to Bytescape! Here's what you can do:     │    │
│  │                                                    │    │
│  │  📰 Your feed is ready — check it out              │    │
│  │  🎨 Customize your profile — make it yours         │    │
│  │  📦 Import your archives — bring your history      │    │
│  │  💬 Chat with friends — start a conversation       │    │
│  │                                                    │    │
│  │  [> GO TO MY FEED]                                 │    │
│  │  [> CUSTOMIZE MY PROFILE]                          │    │
│  └────────────────────────────────────────────────────┘    │
│                                                            │
└────────────────────────────────────────────────────────────┘
```

- Two CTAs: feed (primary) and profile customization (secondary)
- Onboarding marked complete in app DB

### 3.3 Mobile (≤550px)

Same layout, full-screen cards. Wizard steps are full-viewport pages with swipe navigation.

```
┌──────────────────────────┐
│                          │
│       BYTESCAPE          │
│                          │
│  ╔══════════════════════╗│
│  ║ [Sign In] [Create]   ║│
│  ╠══════════════════════╣│
│  ║                      ║│
│  ║ 🦋 Continue w/       ║│
│  ║    Bluesky            ║│
│  ║                      ║│
│  ║ ─── or ───          ║│
│  ║                      ║│
│  ║ Email [_________]    ║│
│  ║ Pass  [_________]    ║│
│  ║                      ║│
│  ║ [> SIGN IN]          ║│
│  ╚══════════════════════╝│
│                          │
└──────────────────────────┘
```

---

## 4. Component Breakdown

### 4.1 Login screen shell

**`AuthScreen` (NEW)**
- Purpose: unified login/signup with tab toggle
- Route: `/login`
- State: `activeTab: 'signin' | 'signup'`, `formData`, `errors`, `loading`, `inviteCodeValid`
- Pre-redirect: stores intended destination in `sessionStorage` for post-login redirect

### 4.2 Sign In form

**`SignInForm` (NEW)**
- Email + password fields
- `> SIGN IN` button → `POST /api/auth/login` → JWT → redirect
- Error states: invalid credentials (401), account not found, network error
- "Forgot password?" link → `/forgot-password` (native accounts)

### 4.3 Create Account form

**`SignUpForm` (NEW)**
- Email + username + password + confirm password
- Invite code field (validated client-side format, server-side verification)
- `> CREATE ACCOUNT` → `POST /api/auth/signup` → JWT → redirect to onboarding
- Validation: email format, username (3-20 chars, alphanumeric + hyphen), password strength (8+ chars), passwords match, invite code format
- Error states: email taken, username taken, invalid invite code, network error

### 4.4 Bluesky OAuth button

**`BlueskyOAuthButton` (KEEP, refined)**
- `🦋 Continue with Bluesky` — full-width, Bluesky blue (#0085ff)
- Initiates OAuth redirect with DPoP + PKCE (AD-01b)
- Works for both sign-in and sign-up (creates account if none exists)
- Loading state: "Connecting to Bluesky..."

### 4.5 Onboarding wizard

**`OnboardingWizard` (REFINE from v1)**
- 3-step wizard with progress indicator (1/3, 2/3, 3/3)
- Step navigation: Back / Next / Skip
- State: `currentStep`, `selectedInterests`, `uploadedArchives`, `matchedFriends`
- Completion writes `onboarding_completed = true` to app DB
- Skippable at every step

### 4.6 Interest picker (onboarding variant)

**`OnboardingInterestPicker` (KEEP)**
- Same as profile InterestWidget picker — static categories + manual entry
- Larger presentation for the onboarding context
- Selection feeds into `POST /api/profile/me` with interests array

### 4.7 Friend discovery step

**`FriendDiscovery` (NEW)**
- Archive upload area (drag-and-drop + file picker)
- Matched contacts list from Bluesky follows (if Bluesky-hosted)
- Batch follow: checkbox selection + "Follow Selected" action
- Match confidence badges (high/medium/low per FR-4)

---

## 5. States

### 5.1 Loading

| Surface | Behavior |
|---|---|
| OAuth redirect | Full-screen spinner: "Connecting to Bluesky..." |
| Login submission | Button shows "Signing in...", fields disabled |
| Signup submission | Button shows "Creating account...", fields disabled |
| Onboarding step transition | Brief fade transition between steps |

### 5.2 Error

| Case | Behavior |
|---|---|
| Invalid credentials | Inline error below password field: "Invalid email or password" |
| Account not found | "No account found with this email. [Create one?]" |
| Email already taken | Inline error on email field |
| Username already taken | Inline error on username field |
| Invalid invite code | Inline error on invite code field: "Invalid or expired invite code" |
| OAuth failure | "Connection failed. Please try again." + retry button |
| Network error | "Connection error. Check your internet and try again." |
| Password too weak | Inline: "Password must be at least 8 characters" |
| Passwords don't match | Inline on confirm field |

### 5.3 Edge cases

- **Invite code expiry** — server returns specific error; UI shows "This invite code has expired"
- **OAuth callback with existing Bytescape account** — auto-links accounts (AD-01b)
- **Username reservation** — common names taken; suggest alternatives ("mika" → "mika-2", "mika.bsky")
- **Password reset flow** — email with time-limited token → reset form → auto-login

---

## 6. Interactions

### 6.1 Tab toggle (Sign In ↔ Create Account)
- Click tab → form swaps with 200ms fade
- Form state preserved per tab (don't clear on switch)
- URL stays `/login` for both

### 6.2 OAuth flow
1. Click `🦋 Continue with Bluesky` → redirect to bsky.social OAuth
2. User authorizes on Bluesky → callback to `/api/auth/callback`
3. Server exchanges code, creates/finds user, issues JWT
4. Redirect to stored destination or onboarding (if new user)

### 6.3 Native signup
1. Fill form → `POST /api/auth/signup`
2. Server validates, creates `did:web`, initializes PDS repo, issues JWT
3. Redirect to onboarding wizard (step 1)

### 6.4 Onboarding wizard navigation
- "Next" → save current step data, advance
- "Back" → return to previous step (preserve data)
- "Skip" → mark onboarding complete, go to feed
- Step 3 "Go to Feed" → mark complete, navigate to `/`

---

## 7. Responsive Behavior

| Breakpoint | Layout |
|---|---|
| Desktop >900px | Centered card (max 480px), generous padding |
| Tablet 551–900px | Centered card (max 420px) |
| Mobile ≤550px | Full-width card with 16px padding, full-viewport wizard steps |

---

## 8. Refinement List

- R-1: Unified login/signup screen with tab toggle (v1 had separate routes)
- R-2: Native email/password signup with invite code validation (AD-13)
- R-3: Friend discovery step in onboarding wizard (FR-4)
- R-4: Onboarding completion stored in app DB, not localStorage
- R-5: Password reset flow for native accounts
- R-6: Username suggestion on conflict

---

## 9. Open Questions

| OQ | Question | Recommendation |
|---|---|---|
| OQ-1 | **Invite code UX** | Should invite codes be a separate step or inline on the signup form? Inline is simpler; separate step allows bulk code entry. **Rec: inline** |
| OQ-2 | **OAuth account linking** | If a user has both a Bytescape account and a Bluesky account, how do they link? Auto-link on OAuth? Manual "Link Bluesky account" in settings? **Rec: auto-link on first OAuth, manual re-link in settings** |
| OQ-3 | **Onboarding wizard mandatory vs optional** | Should interests be required? The feed needs sources to be useful. **Rec: optional but strongly encouraged; empty-feed state handles the no-interests case** |
