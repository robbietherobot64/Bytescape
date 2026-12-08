# Spec Delta — stories/archive

## Purpose

Defines the Vault story archive: timed public data that expires to private —
expired stories become owner-only, reshareable Vault items. This is Bytescape's
designated test case for Atproto Spaces permissioned data once it is usable.

## ADDED Requirements

### Requirement: Archive contents and visibility
Expired-deadline stories SHALL appear in the author's Vault story archive with
media, text, timestamps, and a snapshot of their interaction counts. The
archive is strictly owner-only — no visitor view, no shared links.

#### Scenario: Author opens their archive
- **WHEN** the author opens their Vault story archive
- **THEN** their expired stories are browsable with full content and lifetime
  metadata

#### Scenario: Nobody else can see the archive
- **WHEN** any other user requests the story archive surface or its contents
- **THEN** access is denied; no public endpoint serves archived story content

### Requirement: Real privacy after expiry
After expiry, no copy of the story's content SHALL be reachable through public
network surfaces: the PDS record is deleted and media is served only from
app-controlled storage to the owner. (Honesty: relays may have journaled the
record while it was active.)

#### Scenario: Public fetch after expiry
- **WHEN** anyone fetches the story's record URI or lists the story collection
  after the transition completed
- **THEN** the content is not returned by any Bytescape endpoint and the repo
  record no longer exists

### Requirement: Reshare from archive
The author SHALL be able to reshare an archived story: republished as a new
story (fresh lifetime) or as a regular feed post, using the preserved media.

#### Scenario: Reshare as a new story
- **WHEN** the author reshares an archived story "as story"
- **THEN** a new `com.bytescape.story` record is created with a fresh lifetime
  the author chooses, and the original archive item remains unchanged

#### Scenario: Reshare as a post
- **WHEN** the author reshares an archived story "as post"
- **THEN** a regular feed post is created with the preserved media

### Requirement: Permanent deletion from archive
The author SHALL be able to permanently delete an archive item; deletion
destroys the stored media and metadata with no recoverable copy on Bytescape
surfaces.

#### Scenario: Author deletes an archive item
- **WHEN** the author deletes an archived story
- **THEN** its stored content and metadata are destroyed and it disappears from
  the archive

### Requirement: Spaces-ready boundary
The archive's content access SHALL be gated through a single private-content
boundary (one storage/access path), so the storage mechanism can migrate to
Atproto Spaces permissioned records when Spaces is usable — without changing
user-visible behavior.

#### Scenario: Future storage swap
- **WHEN** the archive storage backend changes (e.g., to Spaces-protected
  records)
- **THEN** archive visibility, reshare, and deletion behavior remain identical
  to users
