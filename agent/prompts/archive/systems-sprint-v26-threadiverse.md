# Sprint v26: Threadiverse Architecture & Schema (Systems Track)

## Objective
Design the architectural foundation for integrating "Threadiverse" platforms (Lemmy, mbin, PieFed) into Bytescape. Unlike microblogging (Bluesky/Mastodon), the Threadiverse uses a link-aggregator model (communities, threads, upvotes/downvotes). The Systems Agent must define how these concepts map to the Universal Container schema and how the authentication and API layers should be structured.

## Tasks
1. **Universal Container Schema Extension**
   - Design how "Communities" (e.g., `!community@lemmy.ml`) are represented in Bytescape's data structures.
   - Extend the engagement metrics schema to support upvote/downvote tallies alongside standard likes/reposts.
   - Define how nested threaded comments (forum style) will map into the existing `ParsedPost` and `FeedEntry` structures.

2. **Authentication Flow Design**
   - Research and define the authentication flows for Lemmy, mbin, and PieFed. Do they support standard OAuth2, or do they require username/password JWT exchanges?
   - Define how these credentials will be securely stored alongside existing Bluesky/Mastodon keys in the redb vault.
   - *Bonus*: Evaluate Pixelfed and PeerTube. Do they implement the Mastodon Client API exactly? If so, define the minimal changes needed to route them through the existing Mastodon connector.

3. **IPC / DataProvider Strategy**
   - We recently identified that `import.rs` and `DataProvider.ts` are monolithic.
   - Define a strategy for adding Threadiverse commands (e.g., `link_lemmy_account`, `fetch_lemmy_feed`) *without* expanding `import.rs`.
   - Propose a modular backend structure (e.g., creating `src-tauri/src/commands/threadiverse.rs`).

## Deliverables
- An updated `TECHNICAL_SPEC.md` section detailing the Threadiverse data mapping.
- A technical architecture plan for the Backend and Frontend agents to execute against, ensuring modular boundaries are respected.
