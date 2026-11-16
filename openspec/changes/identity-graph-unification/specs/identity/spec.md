# Spec Delta — identity

## MODIFIED Requirements

### Requirement: Dual-protocol account
A Bytescape account SHALL carry the identities of the protocols it participates in, cross-referenced so each resolves to the same person — with the ActivityPub side determined by the sign-up provider: a user who signed up with an existing ActivityPub presence (Mastodon) SHALL use that existing actor as their ActivityPub identity, while users without one (Bluesky, email) SHALL have an ActivityPub actor issued by Bytescape. The account's cross-links SHALL make both sides discoverably the same person. The account's social graph SHALL converge on the one account regardless of which network a given follow was issued on.

#### Scenario: Account created via any sign-up path
- **WHEN** a user signs up via Bluesky, Mastodon, or email+password
- **THEN** the resulting account has both an AT identity and an ActivityPub identity, cross-linked so each resolves to the one account

#### Scenario: Bluesky sign-up links to existing DID
- **WHEN** a user signs in with Bluesky
- **THEN** their existing `did:plc` is their AT identity, and an AP actor is minted whose `alsoKnownAs` contains `at://did:plc:...`

#### Scenario: Mastodon sign-up reuses the existing actor
- **WHEN** a user signs in with Mastodon
- **THEN** their existing home-instance actor is their ActivityPub identity, NO local AP actor is created for them, and an AT identity (minted `did:plc` — the OQ1 verdict, 2026-11-14) is minted whose reference is cross-linked to that home-instance actor

#### Scenario: Email sign-up mints both
- **WHEN** a user signs up with email+password
- **THEN** a native AT identity (`did:plc`) and a fresh AP actor are both minted and cross-linked

#### Scenario: Existing did:web account is re-identified
- **WHEN** an account created before the did:plc verdict is migrated (the pre-realignment `did:web` cohort)
- **THEN** its AT identity becomes a per-user `did:plc` for the same account and handle, its content is preserved (see `Re-identify preserves the account's content`), and the cross-links resolve to the new identity

#### Scenario: One person, one graph row per target
- **WHEN** the same Bytescape user follows a target reachable via more than one network representation
- **THEN** the graph presents the follow once as the one person (merged read model dedupes by target identity), not once per network

### Requirement: One account, one person
A single user SHALL NOT appear as two separate people across the two protocols. When multiple protocol identities are present, content and interactions attributed to any of them SHALL resolve to the one Bytescape account, and the user SHALL act on each network as exactly one actor: their existing actor where they already had one, otherwise their issued actor.

#### Scenario: Identity resolution across protocols
- **WHEN** a follow, post, or story references either the AT identity or the AP identity of a Bytescape user
- **THEN** it resolves to the same account, not two

#### Scenario: No second fediverse identity for Mastodon users
- **WHEN** a Mastodon-signed-up user performs an ActivityPub-visible interaction
- **THEN** it is attributed to their home-instance actor, never to a second, Bytescape-minted actor

#### Scenario: Re-keyed DID continuity
- **WHEN** an account's AT identity is re-keyed and swapped (the `did:web` → `did:plc` re-identify)
- **THEN** the account, handle, and content continue as the same person — no duplicate account is created and identity resolution across protocols still converges on the one account

#### Scenario: Mastodon-linked follow write acts as the home actor
- **WHEN** a Mastodon-signed-up user follows a remote account (from a profile page or a post)
- **THEN** the follow is issued as their home-instance actor (via the home instance's REST API with upgraded scope after re-link), attributed to that actor and no other, and the resulting state is reflected in the one account's graph

### Requirement: Stored home-instance authorization
For a Mastodon-signed-up account, the authorization granted to their home instance SHALL be retained server-side so the account can act as its home-instance actor without re-authentication, and SHALL be refreshed so acting continues across token expiry. Authorization SHALL cover the scopes each action needs: follow/unfollow requires `write:follows` (the shipped `read write:favourites` grant is insufficient), and graph-visibility proxying requires `write:accounts`.

#### Scenario: Acting long after sign-up
- **WHEN** a Mastodon-signed-up user performs an interaction days after linking
- **THEN** it is performed as their home-instance actor using valid authorization

#### Scenario: Revoked authorization
- **WHEN** the home instance rejects the stored authorization and it cannot be refreshed
- **THEN** the interaction fails with a visible "re-link" error, and is never silently attributed to another identity

#### Scenario: Insufficient scope surfaces a re-link, not a silent failure
- **WHEN** a Mastodon-linked user attempts a follow/unfollow (or visibility proxy) and the stored token lacks the required scope
- **THEN** the UI shows an instruction-focused re-link prompt requesting the needed scopes, and no follow row is created or attributed to another identity

## ADDED Requirements

### Requirement: Locked account follow approval
A Bytescape account SHALL be able to require approval for incoming follows (a locked account). When locked, an inbound follow SHALL be held as a pending request visible to the account owner rather than auto-accepted, and the account's AP actor SHALL advertise `manuallyApprovesFollowers` accordingly. For Bluesky/AT targets, where the protocol has no approval mechanism, request handling is UI-only on our ingest and SHALL be disclosed as non-enforceable on the AT Protocol network.

#### Scenario: Locked account receives a follow
- **WHEN** a remote user follows a locked Bytescape account
- **THEN** the follow is held as a pending request, the remote side shows its pending state, and no Accept is sent until the owner approves

#### Scenario: Owner approves
- **WHEN** the owner approves a pending follow request
- **THEN** an Accept is sent and the follower is recorded as accepted

#### Scenario: Owner denies
- **WHEN** the owner denies a pending follow request
- **THEN** a Reject is sent and no follower relationship is created

#### Scenario: Unlocked account auto-accepts
- **WHEN** a remote user follows an unlocked Bytescape account
- **THEN** the follow is accepted automatically, exactly as today

#### Scenario: AT-side request caveat disclosed
- **WHEN** a Bluesky/AT-origin follow is subject to approval handling in our UI
- **THEN** the UI states that the AT Protocol does not support follow approval and other clients can still follow directly
