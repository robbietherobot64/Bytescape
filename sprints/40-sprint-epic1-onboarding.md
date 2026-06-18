# Sprint 40 Post-Mortem: Epic 1 Onboarding

**Date:** 2026-06-02
**Status:** Complete (backend + frontend)

## What Was Built (40a — Backend)

- **Email verification system:** email_verifications table, 6-digit codes with 5-attempt lockout, 10-minute expiry, SMTP relay via `lettre`
- **hCaptcha:** validate captcha_token in signup
- **OAuth-only signup:** temp_token JWT flow — OAuth first, pick username second
- **OAuth error handling:** structured JSON errors, instance URL validation
- **Account soft-deletion:** 30-day grace period, "delete now" override, hourly purge, restore

## What Was Built (40b — Frontend)

- **hCaptcha widget** on signup form with submit disabled until verified
- **Email verification flow:** 6-digit code input, resend, error handling
- **OAuth-only signup:** provider buttons on welcome screen → OAuth → pick username → account created
- **OAuth error display:** `apiErrorDisplay()` helper, no more blank screens
- **Account deletion UI:** confirmation dialog, soft-delete/delete-now options, restore button
- **Login error handling:** `ACCOUNT_DELETED`, `ACCOUNT_PENDING` states

## Verification

- `cargo build`: PASS
- `cargo test`: 14/14 pass
- `npm run build`: PASS
- GitNexus: 107 symbols, 26 flows, all within expected scope

## Post-Mortem Questions

1. **What did you think of the result?**

2. **What should we change about the process?**

3. **What should the next sprint focus on?** (Epic 2: GDPR import + account linking fixes, or Epic 3: locked accounts + privacy circles)
