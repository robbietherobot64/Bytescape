# Sprint 28: Import Results Screen (01.6)

**Scenario:** 01 — Explorer's First Import (page 01.6)
**Branch:** `feature/import-results`

## Background

The conversion moment. After import completes, the user needs to see what they gained — posts imported, connections mapped, friends found on the fediverse. Currently the import flow just shows "Imported N items!" with a continue button. This sprint builds the proper Import Results screen per the WDS-4 spec.

**Backend is complete (Sprint 27):**
- `GET /api/import/:session_id/social-graph` returns stats, matches, and unmatched contacts
- `social_graph_matches` table stores confirmed matches
- SSE events send social graph discovery during import

## Required Changes

### 1. Backend: Add session_id to SSE complete event

The streaming import's `complete` event needs to include `session_id` so the frontend can query the social graph endpoint:

```json
{"type":"complete","imported":25,"errors":[],"session_id":"uuid"}
```

File: `bytescape-server/src/api/import.rs` — modify the `complete` event to include `session.id`.

### 2. Frontend API: socialGraph + followUser (BS-215)

Add to `bytescape-frontend/src/utils/api.ts`:

```typescript
socialGraph: async (sessionId: string) => {
  return api(`/api/import/${sessionId}/social-graph`) as Promise<{
    stats: { total_contacts: number; matched_count: number; handle_matched: number; name_matched: number };
    matches: Array<{ user_id: string; display_name: string; handle: string; avatar: string|null; match_type: string; confidence: string; source: string }>;
    unmatched_with_handles: Array<{ contact_name: string; contact_handle: string; source: string }>;
  }>;
}
```

Also update `uploadStream` to return `session_id` from the complete event.

### 3. ImportResults Component (BS-216)

New component at `bytescape-frontend/src/components/ImportResults.tsx`:

**Props:** `{ sessionId: string; importedCount: number; source: string; onContinue: () => void; }`

**Sections:**

1. **Hero Stats** — Celebration heading: "Your [Platform] archive is here!"
   - Three stat cards: Posts imported, Media/Photos, Connections mapped
   - Brief CSS animation on load (scale-in or fade-in)

2. **Social Graph Discovery** — If matches exist:
   - Heading: "N of your friends are already on the fediverse!"
   - List of matched accounts: avatar, display_name, @handle, match_type badge (handle/name)
   - "Follow all (N)" primary button
   - "Review individually" secondary link (expands list with follow toggles)

3. **No matches state** — If no matches:
   - "No friends matched yet. When someone you know imports their archive, we'll connect you!"
   - Still show unmatched contacts with handles as "People you might know on [Platform]"

4. **Next Step CTA:**
   - "Almost done! Pick a few interests to fill your feed even more."
   - Primary button: "Continue to interests →"
   - Secondary: "Skip to my feed"

**Styling:** Mobile-first, max-width 600px, card-based layout, consistent with Bytescape theme variables.

### 4. Wire into LoginFlow (BS-217)

In `bytescape-frontend/src/screens/LoginFlow.tsx`:

- Add new phase: `'import-results'`
- After streaming import completes (the `complete` SSE event), capture `session_id` and `imported` count
- Transition to `'import-results'` phase instead of showing the inline result area
- Pass `sessionId`, `importedCount`, and `source` to ImportResults
- `onContinue` transitions to `'onboarding'` (interest picker)

### 5. Follow All + Review Individually (BS-218)

- **Follow All:** Calls `followApi.follow(userId)` for each matched user in parallel using `Promise.allSettled`, shows "Following N people" confirmation, disables button after.
- **Review Individually:** Expands the matched list with a follow/unfollow toggle button per user. Shows checkmark when followed.

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/src/api/import.rs` | Add session_id to complete SSE event |
| `bytescape-frontend/src/utils/api.ts` | Add socialGraph API, update uploadStream return |
| `bytescape-frontend/src/components/ImportResults.tsx` | New component |
| `bytescape-frontend/src/screens/LoginFlow.tsx` | Add import-results phase, wire ImportResults |

## Verification

```bash
cd bytescape-server && cargo build && cargo test
cd bytescape-frontend && npm run build
```

Manual test:
1. Import a Threads archive through the onboarding flow
2. After import completes, see the Import Results screen with:
   - Hero stats (posts imported, connections mapped)
   - Social graph matches (if any) with Follow All button
   - Continue to interests button
3. If two users have imported complementary archives, matches should appear

## Boundaries

- Do NOT build the discovery feed UI replacement (01.5) — that's Sprint 29
- Do NOT implement RSS feed detection for unmatched contacts — future sprint
- Do NOT implement push notifications — future sprint
- Do NOT build the feed preview teaser — the feed already works, just link to it
- Focus on the results screen + social graph discovery + follow actions

## Post-sprint handoff

Update ROADMAP.md and design log with Import Results status.