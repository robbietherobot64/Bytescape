## C. Messages and chat partitioning
1. Bluesky DM import stores messages as `VaultMessage { owner_did, source, ... }`.
2. Chat UI groups conversations by source:
   - live: `bluesky`, `mastodon`
   - archived: everything else
3. Send composer is enabled only for live conversations.
