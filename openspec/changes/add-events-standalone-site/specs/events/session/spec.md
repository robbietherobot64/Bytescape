# Spec Delta — events/session

## Purpose

One sign-in across the Bytescape site family: session continuity between
`bytescape.social` and `events.bytescape.social` (and future section sites)
without per-site logins, while keeping the existing Bearer flow working.

## ADDED Requirements

### Requirement: Shared session cookie
Successful login and token refresh SHALL also set an HttpOnly session cookie
scoped to `Domain=.bytescape.social` (Secure, SameSite=Lax) carrying the same
session the API already accepts — so a login on any family origin is
authenticated on every family origin. The existing localStorage token flow
continues to work unchanged for the main app.

#### Scenario: Login on main site, use standalone site
- **WHEN** a user signs in on bytescape.social and then opens
  events.bytescape.social
- **THEN** the standalone site recognizes them without a second sign-in

#### Scenario: Login on standalone site
- **WHEN** a user signs in on events.bytescape.social
- **THEN** bytescape.social recognizes them on next load without re-auth

#### Scenario: Cookie is not script-readable
- **WHEN** any client script inspects available cookies
- **THEN** the session cookie is absent (HttpOnly) — XSS cannot exfiltrate it

### Requirement: API accepts cookie or Bearer
Authenticated API requests SHALL accept the session cookie as an alternative to
the `Authorization: Bearer` header, with identical authorization decisions for
the same identity. Both mechanisms may coexist on one request.

#### Scenario: Cookie-authenticated request
- **WHEN** a family-origin page calls an authenticated endpoint with only the
  shared cookie
- **THEN** it succeeds with the same identity and permissions as the equivalent
  Bearer request

#### Scenario: Bearer flow unchanged
- **WHEN** an existing client sends `Authorization: Bearer <jwt>`
- **THEN** behavior is exactly as before this change

### Requirement: Logout clears the family session
Logout SHALL clear both the localStorage tokens and the shared cookie, so no
family origin remains authenticated.

#### Scenario: Logout everywhere
- **WHEN** a user logs out on either origin
- **THEN** subsequent loads of both origins are unauthenticated

### Requirement: Session expiry behaves like the token
The shared cookie SHALL follow the same lifetime/refresh semantics as the
existing access token; refresh SHALL re-issue both cookie and tokens so an
idle family origin does not force re-authentication mid-session.

#### Scenario: Idle origin resumes
- **WHEN** a user returns to events.bytescape.social after the access token
  expired but within the refresh window
- **THEN** the session refreshes transparently and the request succeeds

### Requirement: Cross-origin safety
Because cookie auth removes the Authorization-header CSRF guard, mutating
requests authenticated by cookie SHALL be rejected unless their `Origin` is a
Bytescape family origin (or the request is same-origin). Read requests remain
open per the public browse contract.

#### Scenario: Cross-site forged write
- **WHEN** a third-party site auto-submits a state-changing request to the API
  carrying the user's cookie
- **THEN** it is rejected on the Origin check

#### Scenario: Family cross-origin call
- **WHEN** events.bytescape.social calls a mutating endpoint on the API with
  the cookie and a family Origin
- **THEN** it succeeds

### Requirement: Local development parity
In local development (localhost, any ports), the session SHALL work across the
web dev server and the events dev server without TLS — the cookie's host-only
form (no Domain attribute) applies when the site is not on
`*.bytescape.social`.

#### Scenario: Local sign-in continuity
- **WHEN** a developer signs in on localhost:1420 and opens the events dev
  server on another port
- **THEN** the session carries over — no separate local login flow
