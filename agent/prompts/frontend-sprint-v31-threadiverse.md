# Frontend Sprint v31 — Threadiverse Integration (Track B)

**Priority:** HIGH — First feature sprint after v30 stabilization  
**Depends on:** Sprint v30 complete. Backend B31-1 through B31-5.  
**Estimated effort:** Medium (5 tasks)  
**Goal:** Build the UI for subscribing to fediverse communities, browsing their posts, and interacting with ForumPost items.

---

## Mission

With the backend providing community outbox fetch and ForumPost data (B31 tasks), the frontend delivers the user-facing side: a subscription input, styled ForumPost cards, a community browser, and upvote/downvote interaction controls.

**What already exists from v29/v30:**
- Subscription store (`src/store/nav.ts`) with `subscriptions` state
- SubscriptionsScreen with subscription list
- Content-kind filter chips (including filter by type)
- FeedEntryCard rendering pipeline
- Types already include `community_id`, `community_name`, `upvote_count`, `downvote_count` in `types/index.ts`

---

## Task F31-1: Community Subscription UI 🟡

Add a UI for subscribing to `!community@instance` handles.

**Do:**
1. In `SubscriptionsScreen`, add an input field with placeholder `!community@instance` and a "Subscribe" button.
2. When the user enters a handle like `!technology@lemmy.world`, call `resolve_community_handle` (B31-5).
3. On successful resolution, call the subscription flow — add to `SUBSCRIPTIONS_TABLE` via backend command.
4. Show loading state during resolution, error state on failure (e.g., "Could not find community").
5. After subscribing, add the community to the local subscription list and trigger a feed refresh.
6. Style the input to match existing subscription UI patterns (consistent with `AddSubscription` component).

**Verification:** Entering `!technology@lemmy.world` and clicking Subscribe resolves the community and adds it to the subscriptions list.

---

## Task F31-2: ForumPost Feed Cards 🟡

Create a `FeedEntryCard` variant for `ForumPost` items.

**Do:**
1. In `FeedEntryCard.tsx` (or extract a `ForumPostCard` component), detect `ap_kind === "ForumPost"`.
2. Render a card layout showing:
   - **Community badge** — small badge showing community name + icon (e.g., `!technology`)
   - **Title** — the post title (ForumPost items have titles unlike microblog posts)
   - **Body excerpt** — first ~200 chars of the post body (with "Show more" link)
   - **Upvote/downvote buttons** — with counts (wired to EngagementBar, F31-4)
   - **Author** — the poster's handle
   - **Timestamp** — relative time
3. Use the existing `SourceBadge` component to show the ActivityPub source.
4. Match the card styling to the rest of the feed (consistent padding, spacing, typography).

**Verification:** ForumPost items in the feed render with community badge, title, body, and vote buttons.

---

## Task F31-3: Community Browser 🔴 CRITICAL

Extend the existing ForumScreen or GroupsScreen to display all subscribed communities with their posts.

**Do:**
1. Create or adapt a "Communities" view that lists subscribed communities (using `list_community_subscriptions` from B31-4).
2. Each community in the list shows: name, instance, icon (if available), post count, last fetched time.
3. Clicking a community navigates to a community detail view showing its recent ForumPost items.
4. The community detail view is essentially a filtered feed — only show items with matching `community_id`.
5. Add a "Browse" button or section in the existing Groups/Forum navigation.
6. Community posts should support the same interactions as the main feed (upvote, reply, bookmark).

**Verification:** The community browser lists all subscribed communities. Clicking one shows its posts.

---

## Task F31-4: Upvote/Downvote EngagementBar 🟡

Add upvote/downvote buttons to the `EngagementBar` component for ForumPost items.

**Do:**
1. In `EngagementBar.tsx`, detect `item.ap_kind === "ForumPost"` and render up/down vote buttons alongside existing interactions (like, repost, bookmark).
2. Each button shows the current count and fills/colors when the user has voted.
3. Wire to backend `vote_forum_post` command (B31-3).
4. Optimistic update: increment/decrement the count locally before the backend responds.
5. Handle toggling: clicking an already-voted button undoes the vote (count changes back).

**Verification:** Upvote/downvote buttons appear on ForumPost cards. Clicking toggles the vote state.

---

## Task F31-5: Nested Reply Rendering 🟢

Render nested reply threads for ForumPost items.

**Do:**
1. Extend `ThreadReplies` component to handle `thread_children` on `FeedEntry` objects.
2. Render replies up to 5 levels deep before showing a "Show more replies" link.
3. Each reply shows: author avatar, author name, timestamp, body text.
4. Replies from ForumComment items should be visually distinct from ForumPost items.
5. Nested indentation: each level indented 16px (or a configurable amount) with a subtle thread line.

**Verification:** ForumPost items with replies show nested threads up to 5 levels deep.

---

## Verification Checklist

- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `pnpm test` — all 289 frontend tests pass
- [ ] Community subscription input resolves and subscribes to `!community@instance`
- [ ] ForumPost cards render with community badge, title, body, and vote buttons
- [ ] Community browser lists all subscribed communities
- [ ] Community detail view shows filtered posts
- [ ] Upvote/downvote buttons appear and toggle state
- [ ] Nested reply threads render up to 5 levels
