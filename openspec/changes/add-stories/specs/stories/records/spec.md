# Spec Delta — stories/records

## Purpose

Defines what a story is: a flat, portable, expirable record in the author's own
AT Protocol repository — the convention Bytescape publishes for the Atmosphere.

## ADDED Requirements

### Requirement: Story record schema
A story SHALL be a record of type `com.bytescape.story` in the author's PDS
repository with exactly: `createdAt` (RFC 3339), `expiresAt` (RFC 3339 or
null), optional `text` (≤ 500 chars), and `items` (one to six media items with
standard AT Protocol blob refs). The record stays flat and carries no other
fields.

#### Scenario: Valid story creation
- **WHEN** a client creates a `com.bytescape.story` record with `createdAt`, a
  valid `expiresAt`, and one media item
- **THEN** the record validates against the schema and is written to the
  author's repository via standard record creation

#### Scenario: Invalid record rejection
- **WHEN** a record of this type is missing `createdAt`, has a malformed
  timestamp, or has zero media items
- **THEN** ingestors reject it as invalid

### Requirement: Lifetime selection at composition
The composer SHALL offer exactly three lifetimes: 24 hours, 7 days, and Never,
mapping to `expiresAt` = `createdAt` + duration, or `expiresAt` = null.

#### Scenario: Deadline lifetime
- **WHEN** the author picks 24 hours or 7 days
- **THEN** `expiresAt` is `createdAt` plus the chosen duration

#### Scenario: Never lifetime
- **WHEN** the author picks Never
- **THEN** `expiresAt` is null and the story persists like any permanent record

### Requirement: Expiry semantics
A story with a deadline SHALL stop being shown as a story once `expiresAt` has
passed, regardless of whether the record still exists. Never-stories have no
expiry.

#### Scenario: Expired story is not shown
- **WHEN** a viewer requests stories after a story's `expiresAt`
- **THEN** that story is excluded from every story surface (rail, viewer, and
  the explorer's active views)

#### Scenario: Never-story persists
- **WHEN** an author's Never-story is old
- **THEN** it remains viewable (highlight behavior)

### Requirement: Portability
Stories SHALL live in the author's repository and follow their DID; they migrate
with the account and any conforming client can read them from the repo.

#### Scenario: Account migration
- **WHEN** an account migrates to another PDS
- **THEN** its story records migrate with the repository
