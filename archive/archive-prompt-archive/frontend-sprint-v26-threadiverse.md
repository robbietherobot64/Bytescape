# Sprint v26: Threadiverse UI Integration (Frontend Track)

## Objective
Update the Bytescape interface to support linking, displaying, and interacting with Threadiverse platforms (Lemmy, mbin, PieFed) and potentially other fediverse instances (Pixelfed, PeerTube). Ensure the UI correctly accommodates forum-style threads and community identifiers.

## Tasks
1. **Account Linking UI**
   - Update the Account Settings / Setup screens to include options for linking Lemmy, mbin, and PieFed accounts.
   - Implement the form inputs (Server URL, Username, Password/Token) and wire them up to the new backend IPC commands (`link_threadiverse_account`).
   - If Pixelfed/PeerTube are added via the Mastodon compatibility layer, add them as branded options in the UI that route to the Mastodon auth flow.

2. **Feed Component Enhancements**
   - Extend the `Post` component (or create a variant) to properly display link-aggregator elements:
     - Show the Community Name (e.g., `!technology@lemmy.ml`) prominently.
     - Replace the standard "Heart" like button with Upvote/Downvote arrows when rendering a Threadiverse post.
     - Display threaded replies (if supported by the current feed structure) with proper visual nesting.

3. **State Management Integration**
   - Ensure the new feeds integrate cleanly with the recently refactored `src/store/feedCache.ts`.
   - Update `DataProvider.ts` and `TauriDataProvider.ts` to include the new Threadiverse endpoints. *Keep the interfaces clean.*

## Guardrails
- Ensure responsive design (mobile-friendly and desktop layouts).
- Use the existing theming system (CSS variables) so the new UI components dynamically adapt to the user's chosen theme (e.g., Aero, Midnight).
- Ensure no "God files" are created; create modular React components for the upvote/downvote and community badges.
