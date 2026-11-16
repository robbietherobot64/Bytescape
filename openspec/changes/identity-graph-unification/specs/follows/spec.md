# Spec Delta — follows

## ADDED Requirements

### Requirement: Cross-network follow writes
A user SHALL be able to follow and unfollow any reachable account — Bytescape-local, Bluesky, or fediverse (AP) — from any follow surface (feed post card, profile page), issued on the target's network as the user's identity there: AT `app.bsky.graph.follow` record, AP `Follow` activity (minted-actor caller) or home-instance REST follow (Mastodon-linked caller), or a local `follows` row. Remote handles (`user@host`) SHALL be accepted as targets.

#### Scenario: Follow a Mastodon user from their profile
- **WHEN** a signed-in user opens the profile of `@bob@mastodon.example` and clicks Follow
- **THEN** the follow is issued on the target's network as the user's identity there, and the button shows Following after reload

#### Scenario: Follow a fediverse user from a feed post
- **WHEN** the user clicks Follow on a fediverse post's card
- **THEN** the same cross-network write path runs and the follow state persists in the feed

#### Scenario: Mastodon-linked caller follows a fediverse target
- **WHEN** a Mastodon-signed-up user follows a fediverse account
- **THEN** the follow is issued via their home instance's REST API as their home-instance actor (after scope re-link), never as a Bytescape-minted actor

#### Scenario: Unfollow routes to the issuing path
- **WHEN** the user unfollows a remote account
- **THEN** the undo is issued on the same path the follow used (AT deleteRecord / AP `Undo` / home-REST unfollow / local row delete) and the row reflects it

#### Scenario: Unfollow a home-REST follow
- **WHEN** a Mastodon-linked user unfollows a target they followed via the home instance
- **THEN** the unfollow is proxied to the home instance and the local graph row is removed

### Requirement: Follow state is visible on AP posts
The feed's follow-status enrichment SHALL cover AP-origin posts: a fediverse post's author shows `is_following` consistent with the user's actual follow state (from the merged read model), including the canonical actor URL used when the follow was issued. The follow-status lookup endpoint SHALL be routed (or removed if superseded) — a handler that exists but is unreachable SHALL NOT ship.

#### Scenario: Following state persists across reload
- **WHEN** the user follows a fediverse author from a post and reloads the feed
- **THEN** the post's Follow button shows Following, not snapped back to Follow

#### Scenario: Unreachable handler not shipped
- **WHEN** the follow-status endpoint exists as a handler but is not registered in the route table
- **THEN** validation fails — it is wired up or removed, not left dangling

### Requirement: Follow requests and approval
When the followed account is locked (requires approval), the follow SHALL be recorded as a pending request visible to the target's owner, who can approve (→ follow becomes accepted, `Accept` sent) or deny (→ `Reject` sent, no relationship). The follower's UI SHALL show the pending state with a cancel-request action.

#### Scenario: Follow a locked account
- **WHEN** the user follows a locked Bytescape account
- **THEN** the button shows a pending/requested state with a cancel action, and the target owner sees the request

#### Scenario: Approve from the target side
- **WHEN** the target owner approves the request
- **THEN** the follow becomes accepted on both sides

#### Scenario: Deny from the target side
- **WHEN** the target owner denies the request
- **THEN** no follow relationship exists and the follower's pending state clears

### Requirement: Merged graph read model
Followers and following lists SHALL merge all sources of a user's social graph — local `follows`, inbound AP `followers` (joined with remote-actor display data), the live Bluesky graph, and (for Mastodon-linked accounts) the home-instance graph — into one list per direction, each entry carrying the `network` it came from and the `identity_used`. Duplicates (same person visible on multiple networks) SHALL appear once per target identity. Profile counts SHALL include inbound followers.

#### Scenario: Merged following list
- **WHEN** the user opens their Following list
- **THEN** it shows their Bluesky, fediverse, and local follows together, each tagged with its network

#### Scenario: Inbound followers visible
- **WHEN** a remote user follows a Bytescape actor and the owner opens their Followers list
- **THEN** the remote follower appears with name/avatar and its network

#### Scenario: Mastodon-linked account sees its home graph
- **WHEN** a Mastodon-linked user opens their Followers/Following lists
- **THEN** the home-instance graph is included (read via REST) alongside the rest, tagged with its network

#### Scenario: Counts include inbound followers
- **WHEN** profile counts are displayed
- **THEN** the follower count includes inbound AP followers, not only local `follows` rows
