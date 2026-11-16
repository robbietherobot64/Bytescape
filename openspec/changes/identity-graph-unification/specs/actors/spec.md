# Spec Delta — actors

## ADDED Requirements

### Requirement: AP actor surface is reachable at the reverse proxy
Every ActivityPub request path the actor advertises (actor document, inbox, shared inbox, collections) SHALL reach the backend regardless of the request's `Accept` header or HTTP method. Content negotiation (SPA fallback for browser GETs) SHALL apply to GET requests only; POST/PUT/PATCH/DELETE to AP paths SHALL never be answered with SPA HTML.

#### Scenario: Mastodon delivery POST reaches the inbox
- **WHEN** a remote server POSTs a signed activity to `/{actor}/inbox` or `/inbox` with only `Content-Type: application/activity+json` and no `Accept` header
- **THEN** the request reaches the AP inbox handler (accepted or rejected there by signature check), never the SPA

#### Scenario: Browser GET still serves the SPA
- **WHEN** a browser fetches `/{actor}` with a normal HTML `Accept` header
- **THEN** the SPA is served as today

### Requirement: AP actor document completeness
The actor document SHALL include `endpoints.sharedInbox` and an explicit `manuallyApprovesFollowers` flag reflecting the account's locked state (`false` for an unlocked account). Absence of a flag SHALL NOT be relied on to communicate account state.

#### Scenario: Shared inbox advertised
- **WHEN** a remote server fetches the actor document
- **THEN** `endpoints.sharedInbox` points at the shared inbox URL

#### Scenario: Approval state explicit
- **WHEN** a remote server fetches the actor document of an unlocked account
- **THEN** `manuallyApprovesFollowers` is present and `false`

### Requirement: Serve paginated AP collections
The advertised `followers` and `following` URLs SHALL be served as paginated `OrderedCollection` documents whose `first` property is present on BOTH collections, each page an `OrderedCollectionPage`. This is required for Mastodon to display the lists at all (a missing/non-paginated `first` on either collection makes Mastodon hide both).

#### Scenario: Mastodon displays our collections
- **WHEN** a Mastodon server fetches a Bytescape actor's `followers` and `following` collections
- **THEN** both resolve to paginated collections with `first`, and Mastodon renders the lists instead of "This user has chosen to not make this information available"

#### Scenario: Pagination
- **WHEN** a collection has more items than one page
- **THEN** pages link forward/back and are reachable through `first` / `next`

### Requirement: Visibility-gated collection serving
When the account's graph visibility is `private`, the actor document SHALL omit the `followers`/`following` URLs (or serve collections without `first`) so remote servers render their native hidden state, and SHALL omit `totalItems` in that mode so counts do not leak. This is the canonical Mastodon-native representation of hidden collections (the account is presented as `hide_collections`).

#### Scenario: Private actor hides collections
- **WHEN** a remote server fetches the actor document of a private account
- **THEN** the collections are not exposed as paginated public collections and no item counts are disclosed

#### Scenario: Public actor serves collections
- **WHEN** a remote server fetches the actor document of a public account
- **THEN** both collections are served paginated with `first`, as above

### Requirement: Inbound follow state reflects account lock
Inbound `Follow` handling SHALL reflect the account's locked state: auto-accept and send `Accept` when unlocked; queue as a pending request when locked, sending `Accept` only on owner approval and `Reject` on denial. The `followers` state SHALL record the accepted/pending distinction.

#### Scenario: Unlocked inbound follow auto-accepts
- **WHEN** a signed inbound `Follow` targets an unlocked Bytescape account
- **THEN** a `followers` row is written as accepted and a deterministic `Accept` is queued to the follower's inbox

#### Scenario: Locked inbound follow queues
- **WHEN** a signed inbound `Follow` targets a locked Bytescape account
- **THEN** the follow is held as a pending request and no `Accept` is sent

#### Scenario: Approval releases the request
- **WHEN** the owner approves a queued request
- **THEN** the `followers` row becomes accepted and the `Accept` is queued exactly once
