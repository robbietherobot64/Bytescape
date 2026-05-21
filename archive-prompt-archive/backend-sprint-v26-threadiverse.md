# Sprint v26: Threadiverse Connectors (Backend Track)

## Objective
Implement the Rust backend connectors for Lemmy, mbin, and PieFed, enabling users to link their Threadiverse accounts and sync community feeds into the local redb vault. Ensure the code is strictly modular to avoid bloating the existing `import.rs` monolith.

## Tasks
1. **Threadiverse Connectors**
   - Create new connector modules (e.g., `src-tauri/src/connectors/lemmy.rs`, `mbin.rs`, `piefed.rs`).
   - Implement the authentication logic (likely JWT based for Lemmy) to link accounts.
   - Implement timeline/community feed fetching endpoints for these platforms.
   
2. **Mastodon API Equivalency Check (Bonus)**
   - Test if Pixelfed and PeerTube can be natively supported by passing their base URLs into the existing `connectors/mastodon.rs` logic. Implement any minor tweaks required.

3. **Modular Tauri Commands**
   - Create a new module `src-tauri/src/commands/threadiverse.rs`.
   - Implement the Tauri IPC commands: `link_threadiverse_account`, `remove_threadiverse_account`, `fetch_threadiverse_feed`.
   - Register these commands in the `invoke_handler` in `lib.rs`. Do **not** add these to `import.rs`.

4. **Data Normalization**
   - Parse the incoming API responses from Lemmy/mbin/PieFed and map them into the `ParsedPost` Universal Container struct according to the Systems Agent's schema.

## Guardrails
- Maintain strict type safety.
- Write unit tests for the JSON parsing logic of each new platform to prevent crashes on unexpected API payloads.
- Ensure all network requests respect timeout bounds and do not block the main thread.
