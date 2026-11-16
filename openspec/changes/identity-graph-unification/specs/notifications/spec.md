# Spec Delta — notifications

## Purpose

User-facing notification events for social activity — follow requests, comments, likes, replies — with the Notifications surface and its inline follow-request approve/deny actions.

## ADDED Requirements

### Requirement: Social notification events
The system SHALL create notifications for the account owner on: an inbound follow (or follow request when the account is locked), an inbound like of their content, an inbound reply to their post, and a comment on their content. Events SHALL be recorded in the existing `notifications` store and be distinguishable by type.

#### Scenario: Inbound follow notification
- **WHEN** a remote or local user follows the account owner
- **THEN** a notification of the follow type is created for the owner

#### Scenario: Comment notification
- **WHEN** someone comments on the owner's content
- **THEN** a comment notification is created

#### Scenario: Like notification
- **WHEN** someone likes the owner's content (local like or federated `Like`)
- **THEN** a like notification is created

#### Scenario: Reply notification
- **WHEN** someone replies to the owner's post (local reply or federated `Create` with `inReplyTo`)
- **THEN** a reply notification is created

#### Scenario: No duplicate events
- **WHEN** the same federated interaction is delivered more than once
- **THEN** only one notification is created (dedupe by activity id)

### Requirement: Notifications surface
A Notifications section SHALL list the owner's notifications with type-appropriate rendering (follow, like, reply, comment), mark-as-read, and filters by type. Follow-request notifications SHALL carry inline approve/deny actions.

#### Scenario: List and read
- **WHEN** the owner opens Notifications
- **THEN** their notifications are listed newest-first with unread state and can be marked read

#### Scenario: Filter by type
- **WHEN** the owner filters to one type (e.g. follows)
- **THEN** only notifications of that type are shown

#### Scenario: Approve inline
- **WHEN** the owner taps approve on a follow-request notification
- **THEN** the request is approved (Accept sent per `actors`), the notification reflects the resolution, and the follower list updates

#### Scenario: Deny inline
- **WHEN** the owner taps deny on a follow-request notification
- **THEN** the request is rejected (Reject sent), the notification reflects the denial, and no follower relationship is created

### Requirement: Notification events are cross-network
Notification events SHALL originate from every network the account participates in: AT interactions (likes, replies via the AT surface), AP inbox activities (Follow, Like, Announce, Create-with-`inReplyTo`), and local Bytescape interactions (comments, replies). Each notification SHALL carry the actor and network it came from.

#### Scenario: Federated like
- **WHEN** a Mastodon user likes the owner's AP-visible post
- **THEN** a like notification is created with the remote actor's identity

#### Scenario: Local comment
- **WHEN** another Bytescape user comments on the owner's post
- **THEN** a comment notification is created with the local user's identity

#### Scenario: Network provenance
- **WHEN** any notification renders
- **THEN** its originating network and actor are shown
