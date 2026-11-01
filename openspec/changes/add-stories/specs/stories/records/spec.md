# Spec Delta — stories/records

## Purpose

Defines what a story is: a flat, portable, expirable record in the author's own
AT Protocol repository — the convention Bytescape publishes for the Atmosphere.

## ADDED Requirements

### Requirement: Story record schema
A story SHALL be a record of type `com.bytescape.story` in the author's PDS
repository with exactly: `createdAt` (RFC 3339), `expiresAt` (RFC 3339 or
null), optional `text` (≤ 500 chars), and `items` (one to six media items with
standard AT Protocol blob refs). For cross-protocol fidelity, an item MAY
carry `duration` (display seconds, 1–300) and the record MAY carry `canReact`
and `canReply` booleans (default true). For flexible scheduling it MAY carry
`activeFrom` (RFC 3339; hidden before this time) and `pinned` (boolean,
default false; presentation ordering). No other fields; the record stays flat.

#### Scenario: Valid story creation
- **WHEN** a client creates a `com.bytescape.story` record with `createdAt`, a
  valid `expiresAt`, and one media item
- **THEN** the record validates against the schema and is written to the
  author's repository via standard record creation

#### Scenario: Invalid record rejection
- **WHEN** a record of this type is missing `createdAt`, has a malformed
  timestamp, or has zero media items
- **THEN** ingestors reject it as invalid

#### Scenario: Optional fields default
- **WHEN** a record omits `duration`, `canReact`, `canReply`, `activeFrom`, or
  `pinned`
- **THEN** consumers treat duration as the viewer default, both flags as true,
  the story as immediately active, and the story as unpinned

### Requirement: Lifetime selection at composition
The composer SHALL offer flexible lifetimes with no mandatory expiry window:
quick presets (24 hours, 7 days), a custom end date/time ("Until date…"), an
optional scheduled start ("goes live at"), and Never. The choice maps to
`expiresAt` = chosen end (or null for Never) and `activeFrom` = chosen start
(or omitted for now). A pin-to-front choice maps to `pinned`.

#### Scenario: Preset lifetimes
- **WHEN** the author picks 24 hours or 7 days
- **THEN** `expiresAt` is `createdAt` plus the chosen duration

#### Scenario: Until a chosen date
- **WHEN** the author picks an end date (e.g., the day after a show a month
  out)
- **THEN** `expiresAt` is that date and the story stays live until then

#### Scenario: Scheduled start
- **WHEN** the author sets a future `activeFrom`
- **THEN** the story is hidden from other users' surfaces until that time and
  listed as scheduled in their own stories view

#### Scenario: Never lifetime
- **WHEN** the author picks Never
- **THEN** `expiresAt` is null and the story persists like any permanent record

### Requirement: Expiry semantics
A story with a deadline SHALL stop being shown as a story once `expiresAt` has
passed and transition into the author's private Vault archive (see
stories/archive): hidden from every social surface, still owner-viewable and
reshareable. Never-stories have no expiry.

#### Scenario: Expired story leaves social surfaces
- **WHEN** a viewer requests stories after a story's `expiresAt`
- **THEN** that story is excluded from every social story surface (rail,
  viewer, and the explorer's active views)

#### Scenario: Expired story is archived, not erased
- **WHEN** an author's deadline story expires
- **THEN** it becomes a private Vault archive item (owner-only, reshareable)
  per stories/archive

#### Scenario: Never-story persists
- **WHEN** an author's Never-story is old
- **THEN** it remains viewable (highlight behavior)

### Requirement: Manual deletion is real
An author SHALL be able to delete any of their stories at any time; deletion
destroys the record and its archive copy. No copy survives the author's
explicit deletion.

#### Scenario: Author deletes a story
- **WHEN** the author deletes an active, Never, or archived story
- **THEN** the record and its archive copy are destroyed and no surface serves
  the content afterward

### Requirement: Portability
Stories SHALL live in the author's repository and follow their DID; they migrate
with the account and any conforming client can read them from the repo.

#### Scenario: Account migration
- **WHEN** an account migrates to another PDS
- **THEN** its story records migrate with the repository

### Requirement: Cross-protocol mapping readiness
Story semantics SHALL map losslessly to the ActivityPub Story vocabulary used
by Pixelfed (PAE-06 and its upcoming FEP for Ephemeral Stories): author,
published time, scheduled start, expiry, per-item display duration, media
attachments, and reaction/reply permission flags. A future adapter layer must
be able to translate both directions without schema redesign.

#### Scenario: Outbound mapping
- **WHEN** an adapter maps a deadline story to the AP Story shape
- **THEN** author, published, expiresAt, per-item duration, media, and both
  permission flags carry over without loss

#### Scenario: Inbound mapping
- **WHEN** an adapter maps an AP Story object into a `com.bytescape.story`
  record
- **THEN** its attachment becomes an item and its duration and flags are
  preserved in the optional fields

#### Scenario: Never-stories policy
- **WHEN** a Never-story is considered for an AP mapping where `expiresAt` is
  required
- **THEN** it is excluded from federation (or mapped per a documented adapter
  policy), never silently given a fake expiry
