# Spec Delta

## ADDED Requirements

### Requirement: Own identity is the surfaced username
A protocol sign-up's account SHALL surface the user's own identity as its username/handle
(Bluesky: their handle; Mastodon: their `user@instance` actor), not a generated local name or
a minted native handle. Only an email sign-up receives a locally chosen username, and only a
migrated account (`identity/account-migration`) receives a native handle.

#### Scenario: Bluesky sign-up username
- **WHEN** a user completes Bluesky OAuth sign-up
- **THEN** their account username/handle is their Bluesky handle (e.g.
  `alice.bsky.social`), not a `{name}.test.bytescape.social` form

#### Scenario: Mastodon sign-up username
- **WHEN** a user completes Mastodon OAuth sign-up
- **THEN** their account username is their home-instance actor (e.g. `alice@mastodon.example`),
  not a locally minted name

## MODIFIED Requirements

### Requirement: Dual-protocol account
A Bytescape account SHALL carry the identity of the protocol it signed up through — the user's
own existing identity, never a minted parallel one: a Bluesky sign-up's AT identity is their
existing `did:plc`; a Mastodon sign-up's ActivityPub identity is their existing home-instance
actor. Only a user who arrives with neither identity (email sign-up) SHALL have identities
issued by Bytescape — both an AT identity and an ActivityPub actor, cross-linked. A protocol
sign-up SHALL NOT be apportioned a minted identity for the protocol it arrived through, and
when an account does carry two identities they SHALL be cross-referenced so each resolves to
the same person.

#### Scenario: Account created via any sign-up path
- **WHEN** a user signs up via Bluesky, Mastodon, or email+password
- **THEN** the resulting account carries the identity of its sign-up protocol — the user's own
  — and no parallel minted identity on that protocol

#### Scenario: Bluesky sign-up links to existing DID
- **WHEN** a user signs in with Bluesky
- **THEN** their existing `did:plc` is their AT identity and their surfaced username, and NO
  native AT identity is minted for them (AP presence only via native migration — see
  `identity/account-migration`)

#### Scenario: Mastodon sign-up reuses the existing actor
- **WHEN** a user signs in with Mastodon
- **THEN** their existing home-instance actor is their ActivityPub identity and their surfaced
  username, NO local AP actor is created for them, and NO AT identity is minted for them
  (native AT presence only via native migration)

#### Scenario: Email sign-up mints both
- **WHEN** a user signs up with email+password
- **THEN** a native AT identity (`did:plc`) and a fresh AP actor are both minted and cross-linked

#### Scenario: Existing did:web account is re-identified
- **WHEN** an account created before the did:plc verdict is migrated (the pre-realignment
  `did:web` cohort)
- **THEN** its AT identity becomes a per-user `did:plc` for the same account and handle, its
  content is preserved (see `Re-identify preserves the account's content`), and the
  cross-links resolve to the new identity

### Requirement: One account, one person
A single user SHALL NOT appear as two separate people across the two protocols. Content and
interactions attributed to any of the account's identities SHALL resolve to the one Bytescape
account, and the user SHALL act on each network as exactly one actor: their existing actor
where they already have one. An actor SHALL be issued only where the user has none — email
sign-up dual apportioning or native migration — never alongside an existing identity of theirs.

#### Scenario: Identity resolution across protocols
- **WHEN** a follow, post, or story references either the AT identity or the AP identity of a
  Bytescape user
- **THEN** it resolves to the same account, not two

#### Scenario: No second fediverse identity for Mastodon users
- **WHEN** a Mastodon-signed-up user performs an ActivityPub-visible interaction
- **THEN** it is attributed to their home-instance actor, never to a second,
  Bytescape-minted actor

#### Scenario: No second Bluesky identity for Bluesky users
- **WHEN** a Bluesky-signed-up user performs an AT-visible action (post, follow, story)
- **THEN** it is attributed to their real `did:plc`, never to a second, Bytescape-minted AT
  identity

#### Scenario: Re-keyed DID continuity
- **WHEN** an account's AT identity is re-keyed and swapped (the `did:web` → `did:plc`
  re-identify)
- **THEN** the account, handle, and content continue as the same person — no duplicate account
  is created and identity resolution across protocols still converges on the one account

### Requirement: Retirement of superseded minted actors
A minted AP actor that is superseded (its user acts via an identity of their own instead —
their home-instance actor for a Mastodon sign-up, their real `did:plc` for a Bluesky
sign-up) SHALL be retired so remotes no longer treat it as a live person: its actor id
SHALL serve a deletion/tombstone form instead of a live actor document, and its
WebFinger/actor discovery SHALL stop resolving it as live.

#### Scenario: Cross-links after retirement
- **WHEN** a superseded minted actor is retired
- **THEN** the account's cross-links point at the surviving identities only

#### Scenario: Remote fetches a retired actor
- **WHEN** a remote server dereferences a retired minted actor's id
- **THEN** it receives a tombstone/deletion form, not a live actor document

#### Scenario: Remote looks up the retired handle
- **WHEN** a remote server WebFingers the retired actor's handle
- **THEN** resolution no longer yields the retired actor as a live identity

#### Scenario: Bluesky-signup minted actor is retired
- **WHEN** a minted AP actor apportioned to a Bluesky-signed-up account is superseded under
  the amended model
- **THEN** it is retired like any superseded minted actor (tombstone serving, discovery
  stops) while the account's real `did:plc` and its content remain untouched
