pub mod accounts;
pub mod auth;
pub mod chat;
pub mod did_doc;
pub mod events;
pub mod exchange;
pub mod feed;
pub mod games;
pub mod import;
pub mod import_facebook;
pub mod import_instagram;
pub mod import_threads;
pub mod media;
pub mod mutes;
pub mod notifications;
pub mod profile;
pub mod rss;
pub mod search;
pub mod settings;
pub mod social_graph;
pub mod subscriptions;

use axum::Router;
use crate::AppState;

/// Mount API routes onto the given router.
pub fn routes(router: Router<AppState>) -> Router<AppState> {
    router
        // AT Protocol DID document resolution
        .route("/{handle}/.well-known/did.json", axum::routing::get(did_doc::get_did_document))
        // Native signup + login (email/password, invite code, email verification)
        .route("/api/auth/register", axum::routing::post(auth::register))
        .route("/api/auth/verify-email", axum::routing::post(auth::verify_email))
        .route("/api/auth/resend-verification", axum::routing::post(auth::resend_verification))
        .route("/api/auth/login", axum::routing::post(auth::login))
        // Bluesky OAuth sign-in (DPoP + PKCE)
        .route("/api/auth/bluesky/authorize", axum::routing::get(auth::bluesky_authorize))
        .route("/api/auth/bluesky/callback", axum::routing::get(auth::bluesky_callback))
        // Bluesky OAuth signup-flow entry (POST alias from the login landing)
        .route("/api/auth/oauth-signup/bluesky", axum::routing::post(auth::bluesky_signup_authorize))
        // Bluesky OAuth signup-flow callback (GET alias)
        .route("/api/auth/oauth-signup/bluesky/callback", axum::routing::get(auth::bluesky_callback))
        // Session management
        .route("/api/auth/refresh", axum::routing::post(auth::refresh_session))
        .route("/api/auth/logout", axum::routing::post(auth::logout))
        .route("/api/auth/me", axum::routing::get(auth::get_current_user))
        // Password reset (native accounts)
        .route("/api/auth/request-password-reset", axum::routing::post(auth::request_password_reset))
        .route("/api/auth/reset-password", axum::routing::post(auth::reset_password))
        // Account deletion
        .route("/api/auth/account", axum::routing::delete(auth::delete_account))
        // OAuth client metadata (required for AT Protocol OAuth)
        .route("/oauth/client-metadata.json", axum::routing::get(auth::client_metadata))
        // AppView record query endpoints
        .route(
            "/xrpc/com.bytescape.appview.listRecords",
            axum::routing::get(crate::appview::record_query::list_records),
        )
        .route(
            "/xrpc/com.bytescape.appview.countRecords",
            axum::routing::get(crate::appview::record_query::count_records),
        )
        // BYTES-49: Handle resolver endpoints (DID ↔ handle)
        .route(
            "/xrpc/com.bytescape.appview.resolveHandle",
            axum::routing::get(crate::appview::handle_resolver::resolve_handle_xrpc),
        )
        .route(
            "/xrpc/com.bytescape.appview.resolveDid",
            axum::routing::get(crate::appview::handle_resolver::resolve_did_xrpc),
        )
        .route(
            "/xrpc/com.bytescape.appview.resolveHandles",
            axum::routing::get(crate::appview::handle_resolver::resolve_handles),
        )
        // BYTES-49: Custom lexicon collection query endpoints
        .route(
            "/xrpc/com.bytescape.appview.listLexiconRecords",
            axum::routing::get(crate::appview::lexicon_index::list_lexicon_records),
        )
        .route(
            "/xrpc/com.bytescape.appview.countLexiconRecords",
            axum::routing::get(crate::appview::lexicon_index::count_lexicon_records),
        )
        .route(
            "/xrpc/com.bytescape.appview.listCustomCollections",
            axum::routing::get(crate::appview::lexicon_index::list_custom_collections),
        )
        // Feed API endpoints (v2 frontend)
        .route("/api/feed", axum::routing::get(feed::get_feed))
        // Frontend contract aliases (frontend calls these; same FeedResponse shape)
        .route("/api/feed/combined", axum::routing::get(feed::get_feed))
        .route("/api/discover", axum::routing::get(feed::get_feed))
        .route("/api/feed/friends", axum::routing::get(feed::get_friends))
        .route("/api/feed/follows", axum::routing::get(feed::get_follows))
        // Frontend friendsApi.mutual() → /api/friends (FriendEntry shape, avatar_url≈avatar)
        .route("/api/friends", axum::routing::get(feed::get_friends))
        .route("/api/feed/search", axum::routing::get(feed::search_sources))
        .route("/api/feed/like", axum::routing::post(feed::like_post))
        .route("/api/feed/like/delete", axum::routing::delete(feed::unlike_post))
        .route("/api/feed/repost", axum::routing::post(feed::toggle_repost))
        .route("/api/feed/react", axum::routing::post(feed::react_post))
        .route("/api/feed/comments", axum::routing::get(feed::get_comments))
        .route("/api/feed/comments", axum::routing::post(feed::create_comment))
        .route("/api/feed/comment/{id}", axum::routing::delete(feed::delete_comment))
        .route("/api/feed/post", axum::routing::post(feed::create_post))
        .route("/api/feed/post", axum::routing::delete(feed::delete_post))
        .route("/api/feed/sources", axum::routing::post(feed::add_source))
        .route("/api/feed/sources", axum::routing::delete(feed::remove_source))
        .route("/api/feed/sources", axum::routing::get(feed::get_sources))
        // Subscription endpoints (v2 frontend subscriptionApi)
        .route("/api/subscriptions", axum::routing::get(subscriptions::list_subscriptions))
        .route("/api/subscriptions", axum::routing::post(subscriptions::create_subscription))
        .route("/api/subscriptions/{id}", axum::routing::patch(subscriptions::toggle_subscription))
        .route("/api/subscriptions/{id}", axum::routing::delete(subscriptions::delete_subscription))
        // RSS subscriptions (v2 frontend rssApi)
        .route("/api/rss/subscriptions", axum::routing::get(rss::list_rss))
        .route("/api/rss/subscriptions", axum::routing::post(rss::create_rss))
        .route("/api/rss/subscriptions/{id}", axum::routing::delete(rss::delete_rss))
        .route("/api/rss/feed", axum::routing::get(rss::rss_feed))
        // Profile API endpoints (v2 frontend)
        .route("/api/profile/me", axum::routing::get(profile::get_my_profile))
        .route("/api/profile/me", axum::routing::put(profile::update_my_profile))
        // Settings API (BYTES-54): app-wide appearance prefs — theme,
        // app-wide toggle, sanitized custom CSS. App DB only (AD-01b).
        .route("/api/settings", axum::routing::get(settings::get_settings))
        .route("/api/settings/appearance", axum::routing::patch(settings::update_appearance))
        .route("/api/profile/{handle}", axum::routing::get(profile::get_profile))
        .route("/api/profile/{handle}/feed", axum::routing::get(profile::get_profile_feed))
        .route("/api/profile/{handle}/follow", axum::routing::post(profile::follow_profile))
        .route("/api/profile/{handle}/follow", axum::routing::delete(profile::unfollow_profile))
        .route("/api/profile/{handle}/followers", axum::routing::get(profile::get_followers))
        .route("/api/profile/{handle}/following", axum::routing::get(profile::get_following))
        .route("/api/profile/{handle}/comments", axum::routing::get(profile::get_comments))
        .route("/api/profile/{handle}/comments", axum::routing::post(profile::post_comment))
        .route("/api/profile/{handle}/comments/{comment_id}", axum::routing::delete(profile::delete_comment))
        .route("/api/profile/{handle}/wall", axum::routing::get(profile::get_wall))
        .route("/api/profile/{handle}/wall", axum::routing::post(profile::post_wall))
        .route("/api/profile/{handle}/wall/{wall_id}", axum::routing::delete(profile::delete_wall))
        .route(
            "/api/profile/{handle}/wall/{wall_id}/promote",
            axum::routing::post(profile::promote_wall),
        )
        // Notifications (FR-25): feed (type-filterable), unread badge,
        // read tracking, real-time SSE stream
        .route("/api/notifications", axum::routing::get(notifications::list_notifications))
        .route(
            "/api/notifications/unread-count",
            axum::routing::get(notifications::unread_count),
        )
        .route(
            "/api/notifications/{id}/read",
            axum::routing::post(notifications::mark_read),
        )
        .route(
            "/api/notifications/read-all",
            axum::routing::post(notifications::mark_all_read),
        )
        .route(
            "/api/notifications/stream",
            axum::routing::get(notifications::stream),
        )
        // Mutes (FR-26 — BYTES-61): one-directional mute list — add, remove,
        // view. Enforcement: feed hides muted authors; notifications are
        // suppressed at insert time (db helper).
        .route("/api/mutes", axum::routing::get(mutes::list_mutes))
        .route("/api/mutes", axum::routing::post(mutes::mute_account))
        .route("/api/mutes/{did}", axum::routing::delete(mutes::unmute_account))
        // Archive import pipeline (FR-1): ZIP upload → SSE progress → vault
        .route(
            "/api/import/upload",
            axum::routing::post(import::upload)
                .layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route(
            "/api/import/progress/{session_id}",
            axum::routing::get(import::import_progress),
        )
        .route("/api/import/sessions", axum::routing::get(import::list_sessions))
        // Vault (FR-5) + imported media blob serving
        .route("/api/vault", axum::routing::get(import::vault))
        .route("/api/blobs/{cid}", axum::routing::get(import::get_blob))
        // Social graph reconstruction (FR-4): matched contacts + follow actions
        .route("/api/social-graph/matches", axum::routing::get(social_graph::get_matches))
        .route("/api/social-graph/follow", axum::routing::post(social_graph::follow_one))
        .route("/api/social-graph/follow-all", axum::routing::post(social_graph::follow_all))
        // Media gallery (FR-12): merged live + imported media, filterable by
        // source (FB/IG/Bluesky) and type (image/video)
        .route("/api/media", axum::routing::get(media::get_media))
        // Media upload for composer attachments (FR-13): multipart image →
        // IPLD blob, returns CID for POST /api/feed/post
        .route("/api/media/upload", axum::routing::post(media::upload_media))
        // Accounts (FR-27 / FR-14): identity + linked accounts for
        // cross-post availability, plus security + data actions.
        .route("/api/accounts", axum::routing::get(accounts::list_accounts))
        .route("/api/accounts/me", axum::routing::get(accounts::get_my_account))
        .route(
            "/api/accounts/password",
            axum::routing::patch(accounts::change_password),
        )
        .route(
            "/api/accounts/link/bluesky",
            axum::routing::delete(accounts::unlink_bluesky),
        )
        .route("/api/accounts/export", axum::routing::get(accounts::export_data))
        // archive, marketplace, group chat — grouped by lexicon type
        .route("/api/search", axum::routing::get(search::search))
        // Events (FR-17 — BYTES-62): community.lexicon.calendar.event +
        // community.lexicon.calendar.rsvp records; browse (sort/search/
        // location), create, RSVP going|interested|not_going, clear RSVP.
        // Comments + reactions on events reuse /api/feed/* subject checks.
        .route("/api/events", axum::routing::get(events::list_events))
        .route("/api/events", axum::routing::post(events::create_event))
        .route("/api/events/{uri}", axum::routing::get(events::get_event))
        .route("/api/events/{uri}/rsvp", axum::routing::post(events::set_rsvp))
        .route("/api/events/{uri}/rsvp", axum::routing::delete(events::clear_rsvp))
        // Marketplace (FR-21 — BYTES-64): com.bytescape.exchange.listing
        // records; browse (search/category/sort/status/author), detail with
        // view counting, create, owner-only edit/status/delete, categories.
        .route("/api/exchange/listings", axum::routing::get(exchange::list_listings))
        .route("/api/exchange/listings", axum::routing::post(exchange::create_listing))
        .route(
            "/api/exchange/listings/{uri}",
            axum::routing::get(exchange::get_listing),
        )
        .route(
            "/api/exchange/listings/{uri}",
            axum::routing::patch(exchange::update_listing),
        )
        .route(
            "/api/exchange/listings/{uri}",
            axum::routing::delete(exchange::delete_listing),
        )
        .route(
            "/api/exchange/listings/{uri}/status",
            axum::routing::post(exchange::set_listing_status),
        )
        .route("/api/exchange/categories", axum::routing::get(exchange::list_categories))
        // Games directory (FR-18 — BYTES-64): discovery portal — AT Protocol
        // games users can log into with their Bluesky identity. No hosting;
        // entries link out to the game's own site.
        .route("/api/games", axum::routing::get(games::list_games))
        .route("/api/games/categories", axum::routing::get(games::list_game_categories))
        // Chat (FR-19 + FR-20 — BYTES-63): 1:1 DMs via chat.bsky.convo.*
        // (Bytescape as chat client, AD-01d Layer 1) + Roomy-style group
        // chat via space.bytescape.* lexicons (Space → Room → Message,
        // AD-01d Layer 2) with reply_to threading.
        .route("/api/chat/convos", axum::routing::get(chat::list_convos))
        .route("/api/chat/convos", axum::routing::post(chat::create_convo))
        .route(
            "/api/chat/conversations",
            axum::routing::get(chat::list_conversations),
        )
        .route(
            "/api/chat/conversations",
            axum::routing::post(chat::start_conversation),
        )
        .route(
            "/api/chat/convos/{id}/messages",
            axum::routing::get(chat::get_convo_messages),
        )
        .route(
            "/api/chat/convos/{id}/messages",
            axum::routing::post(chat::send_dm),
        )
        .route(
            "/api/chat/convos/{id}/read",
            axum::routing::post(chat::mark_convo_read),
        )
        .route(
            "/api/chat/convos/{id}/mute",
            axum::routing::post(chat::mute_convo),
        )
        .route(
            "/api/chat/convos/{id}/unmute",
            axum::routing::post(chat::unmute_convo),
        )
        .route(
            "/api/chat/convos/{id}/leave",
            axum::routing::post(chat::leave_convo),
        )
        // Group chat: spaces
        .route("/api/chat/spaces", axum::routing::get(chat::list_spaces))
        .route("/api/chat/spaces", axum::routing::post(chat::create_space))
        .route("/api/chat/spaces/{uri}", axum::routing::get(chat::get_space))
        .route(
            "/api/chat/spaces/{uri}",
            axum::routing::patch(chat::update_space),
        )
        .route(
            "/api/chat/spaces/{uri}",
            axum::routing::delete(chat::delete_space),
        )
        .route(
            "/api/chat/spaces/{uri}/join",
            axum::routing::post(chat::join_space),
        )
        .route(
            "/api/chat/spaces/{uri}/members",
            axum::routing::delete(chat::leave_space),
        )
        .route(
            "/api/chat/spaces/{uri}/members",
            axum::routing::get(chat::list_members),
        )
        .route(
            "/api/chat/spaces/{uri}/members/{did}",
            axum::routing::patch(chat::update_member_role),
        )
        // Group chat: rooms
        .route(
            "/api/chat/spaces/{uri}/rooms",
            axum::routing::post(chat::create_room),
        )
        .route(
            "/api/chat/spaces/{uri}/rooms",
            axum::routing::get(chat::list_rooms),
        )
        .route(
            "/api/chat/rooms/{uri}",
            axum::routing::patch(chat::update_room),
        )
        .route(
            "/api/chat/rooms/{uri}",
            axum::routing::delete(chat::delete_room),
        )
        // Group chat: messages (threads via reply_to)
        .route(
            "/api/chat/rooms/{uri}/messages",
            axum::routing::get(chat::list_messages),
        )
        .route(
            "/api/chat/rooms/{uri}/messages",
            axum::routing::post(chat::send_message),
        )
        .route(
            "/api/chat/messages/{uri}",
            axum::routing::patch(chat::update_message),
        )
        .route(
            "/api/chat/messages/{uri}",
            axum::routing::delete(chat::delete_message),
        )

}
