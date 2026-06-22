# Sprint 24: Welcome/First-Session Screen (01.3)

**Scenario:** 01 — Explorer's First Import
**Page:** 01.3 — Welcome / First Session
**Priority:** P1 (gateway for all onboarding paths)
**Feature branch:** `feature/welcome-first-session`

## Background

The current LoginFlow has a `welcome` phase showing "1. Login / 2. Create Account" — this is the **landing page** (01.1), not the first-session page. After signup and account setup, users go directly to the interest picker (01.7). There is no 3-path choice screen.

The spec calls for a **Welcome/first-session** screen (01.3) that presents three commitment levels: Connect accounts (instant), Import archive (2 min), or Pick interests (30 sec). This is the gateway that all onboarding paths flow through.

## Current State

- `LoginFlow.tsx` (738 lines) handles all auth phases
- Phase flow: `welcome` → `method` → (`email-signup` | `email-login` | `oauth-signup` | `bluesky` | `mastodon` | `other-fediverse` | `google`) → `setup` → `onboarding` → `boot` → `done`
- `handleSetupComplete` goes to `onboarding` if new user, `done` otherwise
- Interest picker (01.7) already exists in `onboarding` phase
- No 3-path choice screen exists

## Required Changes

### 1. Add `first-session` Phase to LoginFlow

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx`

Add `first-session` to the Phase type. After `setup` completes (handleSetupComplete), instead of going directly to `onboarding`, go to `first-session`.

### 2. Build Welcome/First-Session Component

**File:** `bytescape-frontend/src/screens/LoginFlow.tsx` (or extract to `WelcomeScreen.tsx` if cleaner)

Three path cards:

**Card A: Connect your accounts** (Instant)
- Icon: 🔗 or link icon
- Heading: "Connect your fediverse accounts"
- Description: "Link your Mastodon, Bluesky, Lemmy, or Reddit account. Your feed is populated instantly."
- Platform badges: Mastodon, Bluesky, Lemmy, Reddit with "Instant" badge
- CTA: "Connect account" (primary button, highlighted)
- If user signed up via OAuth: shows "[Platform] connected ✓" and "Connect another?"

**Card B: Import your archive** (2 min)
- Icon: 📦 or upload icon
- Heading: "Bring your Facebook and Instagram history"
- Description: "Upload your data archive. Your posts, photos, and connections become part of your Bytescape feed."
- Platform badges: Facebook, Instagram with "2 min setup" badge
- CTA: "Import archive" (secondary button)
- Note: "Takes 2 minutes to start. Facebook/Instagram archives take 1-2 days to prepare — we'll notify you when ready."

**Card C: Discover something new** (30 sec)
- Icon: ⭐ or star icon
- Heading: "Discover something new"
- Description: "Choose topics you're interested in and we'll fill your feed with relevant posts."
- CTA: "Pick interests" (tertiary button)

**Skip link:** "Skip for now" → navigates to interest picker with 3-interest minimum gate

### 3. Wire the Three Paths

- **Connect card click** → Set phase to existing OAuth method selector (reuse `method` phase with `isNewUser=false` context, or route to AccountsScreen with link-mode active)
- **Import card click** → Navigate to AccountsScreen import section (placeholder until 01.4-01.6)
- **Interests card click** → Set phase to `onboarding` (existing interest picker)
- **Skip link** → Set phase to `onboarding` with 3-minimum gate enforcement

### 4. 3-Interest Minimum Gate

The existing interest picker has no minimum. Add enforcement:
- If user tries to skip with < 3 interests selected, show: "Pick at least 3 interests to get started"
- Disable "Skip" button (or show inline message) until 3 interests are selected
- Once 3+ selected, "Skip" becomes "Follow N interests" (existing behavior)

### 5. OAuth-Aware Variant

If user arrived via OAuth sign-up (Bluesky/Mastodon/Google):
- Card A shows "[Platform] connected ✓" for the already-connected platform
- Card A CTA changes to "Connect another account"
- Card B is promoted as the next recommended step

## Acceptance Criteria

- [ ] New `first-session` phase renders after account setup for new users
- [ ] Three path cards display correctly: Connect (instant), Import (2 min), Interests (30 sec)
- [ ] Connect card navigates to existing OAuth/account linking flow
- [ ] Import card navigates to AccountsScreen import section
- [ ] Interests card navigates to interest picker (onboarding phase)
- [ ] Skip link navigates to interest picker
- [ ] 3-interest minimum gate enforced: cannot proceed with < 3 interests
- [ ] OAuth-aware variant: Card A shows connected platform when user signed up via OAuth
- [ ] Mobile layout works (3 cards stack vertically)
- [ ] Desktop layout works (3 cards in a row or stacked with wider cards)
- [ ] Card animations (stagger in, 100ms between each) — optional, nice-to-have
- [ ] Existing auth flows untouched — login, signup, OAuth all still work

## Boundaries

- Do NOT modify existing OAuth flows — they work
- Do NOT build import upload/processing/results screens (01.4-01.6) — separate sprint
- Do NOT modify the interest picker layout — only add minimum-gate enforcement
- Do NOT modify the landing page (01.1) — it already works
- Import card route is a placeholder pointing to AccountsScreen until 01.4 is built

## Verification

1. `npm run build` — clean frontend build
2. Sign up with email → see Welcome screen with 3 cards
3. Click Connect → navigate to account linking
4. Click Import → navigate to AccountsScreen import section
5. Click Interests → navigate to interest picker
6. Click Skip → interest picker with 3-minimum gate
7. Sign up via Bluesky OAuth → Card A shows "Bluesky connected ✓"
8. Select < 3 interests → cannot skip/proceed
9. Select 3+ interests → "Follow N interests" button works

## Post-Sprint Handoff

Update ROADMAP.md:
- Welcome/First-Session screen (01.3) — complete
- Note: Import path routes to AccountsScreen as placeholder