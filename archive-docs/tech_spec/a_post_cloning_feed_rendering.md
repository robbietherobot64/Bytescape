## A. Post cloning + feed rendering
> **See §6.2 for the comprehensive feed rebuild specification (v2, 2026-04-04).**
1. Fetch from all linked accounts: Bluesky timeline, Mastodon home, Pixelfed feed, PeerTube subscriptions, saved feeds, and archive posts.
2. Normalize to `BytescapeItem` and save to `ITEMS_TABLE`.
3. Frontend adapter converts to `FeedEntry` (unified display type).
4. Feed UI loads **one page** (default 30 items) per tab.
5. Media URLs: HTTP/HTTPS CDN URLs used directly in `<img>`. Vault `blob:HASH` resolved lazily for visible items ± 3 only.
6. Bluesky images: use `thumb` URLs (500px) in feed. Fullsize loaded on gallery tap. AP instances: use `small`/`preview` variants.
7. State hard-capped at 150 items. Oldest evicted when cap exceeded.
8. Tab data stored in Zustand; only active tab renders to DOM. Source toggles in Following tab filter by platform.
