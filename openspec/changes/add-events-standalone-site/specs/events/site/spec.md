# Spec Delta — events/site

## Purpose

The packaging and deployment contract: Events exists as an independently
deployable site in a workspace layout, and the main app integrates it by
importing the same shared UI — the pattern later section sites (Classifieds,
Groups, Messaging) will repeat.

## ADDED Requirements

### Requirement: Workspace layout
The frontend SHALL be an npm workspace with at least: `apps/web` (the existing
Bytescape app, moved from `bytescape-frontend/`), `apps/events` (the standalone
Events SPA), and `packages/events-ui` (shared Events components + their styles).
Each app builds independently from its own entry point; shared code is consumed
via workspace packages, not copied. The Rust server and Cargo layout are
unchanged.

#### Scenario: Independent builds
- **WHEN** CI or a deploy script builds `apps/events`
- **THEN** it does not build `apps/web`, and vice versa — each produces its own
  static output

#### Scenario: No duplicated component trees
- **WHEN** event browse/detail/create/RSVP UI is compared between the two apps
- **THEN** both import it from `packages/events-ui` — one implementation

#### Scenario: Server untouched by restructure
- **WHEN** the workspace restructure lands
- **THEN** `cargo build`/`cargo run` and all server routes behave exactly as
  before

### Requirement: Standalone site deployment
`events.bytescape.social` SHALL serve the `apps/events` build as a static SPA
with the same proxy shape as the existing site blocks: `/api`, `/oauth`,
`/uploads` (and `/xrpc`) forwarded to the shared backend on `:8080`, SPA
fallback for everything else. On-demand TLS covers the subdomain through the
existing `/caddy/ask` gate. Deploying the events site MUST NOT require
rebuilding or redeploying `apps/web`, and vice versa.

#### Scenario: Site is live
- **WHEN** the events build is deployed and DNS/TLS provision
- **THEN** https://events.bytescape.social serves the standalone app and its
  API calls reach the shared backend

#### Scenario: Independent deploy
- **WHEN** only Events UI changes ship
- **THEN** only the events static output is replaced; `bytescape.social` keeps
  serving its previous build throughout

#### Scenario: App-down resilience for metadata
- **WHEN** the backend is down
- **THEN** the events static site still serves its shell (SPA fallback), and
  OAuth client metadata served statically remains reachable, matching the
  existing downtime guarantees

### Requirement: Main app mounts the shared package
The main app's Events nav item SHALL be enabled and render the same shared
package (its Events tab), backed by the same API. Events created or RSVPed on
either surface appear on the other without sync jobs (shared index). The
superseded legacy events screen components are removed, not left half-wired.

#### Scenario: Nav item enabled
- **WHEN** a user opens the main app's left navigation
- **THEN** Events is a live item opening the Events tab (no longer greyed out)

#### Scenario: Cross-surface state
- **WHEN** a user RSVPs in the main app and later opens the standalone site
- **THEN** their RSVP and the event's counts are current there immediately

#### Scenario: No dead legacy screen
- **WHEN** the cutover completes
- **THEN** the superseded `EventsScreen`-era components and their unreferenced
  styles are deleted; a single Events implementation remains in the repo

### Requirement: Section-site pattern is repeatable
The workspace/deploy shape introduced here SHALL be organized so a later
Classifieds or Groups site adds `apps/<section>` + `packages/<section>-ui`
plus a Caddy block without restructuring the workspace again.

#### Scenario: Adding the next section
- **WHEN** the next section site starts
- **THEN** it lands as new workspace members following the established layout,
  with no changes to `apps/web` or `apps/events` required

### Requirement: Development workflow
Each app SHALL have a dev script proxying to a locally running backend (as the
web app does today on port 1420), and workspace-level scripts SHALL run either
or both. Local development of Events MUST NOT require deploying anything.

#### Scenario: Events dev loop
- **WHEN** a developer runs the events dev server with the backend running
- **THEN** the site works at localhost with API proxying, hot reload included

#### Scenario: Web dev unaffected
- **WHEN** the existing web dev command runs
- **THEN** it starts as before (same port, same proxies)
