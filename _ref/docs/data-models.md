# Bytescape — Data Models

**Date:** 2026-05-28

## Database Overview

20 SQL migration files (001–023) covering 20+ tables. All migrations use `CREATE TABLE IF NOT EXISTS` for idempotency. Foreign keys use `ON DELETE CASCADE` for cleanup.

## Entity Relationship Summary

```
users ──1:1──> ap_actors
users ──1:N──> posts, linked_accounts, follows, followers, subscriptions
users ──1:N──> wall_posts, reactions, events, import_sessions
users ──1:N──> delivery_queue, media, rss_feed_items, chat_messages
posts ──1:N──> media, reactions
events ──1:N──> event_rsvps, event_comments
users ──1:N──> forum_topics, forum_replies
users ──1:N──> exchange_listings, exchange_messages
```

## Table Schemas

### users
| Column | Type | Default | Notes |
|--------|------|---------|-------|
| id | UUID PK | gen_random_uuid() | |
| username | TEXT | | UNIQUE, NOT NULL |
| display_name | TEXT | '' | |
| email | TEXT | | UNIQUE, nullable for OAuth-only |
| password_hash | TEXT | | Argon2id hash |
| public_key | TEXT | | Hex-encoded Ed25519 (64 chars) |
| encrypted_privkey | TEXT | | Client-side key, server stores for sync |
| recovery_escrow | TEXT | | Blind escrow bundle (JSON) |
| bio | TEXT | '' | |
| avatar_url | TEXT | | |
| header_url | TEXT | | |
| theme | TEXT | 'default' | 'default', 'terminal', 'geocities', 'xp' |
| custom_css | TEXT | '' | |
| location | TEXT | | Added in migration 005 |
| website | TEXT | | |
| pronouns | TEXT | | |
| relationship_status | TEXT | | |
| birthday | DATE | | |
| occupation | TEXT | | |
| interests | TEXT[] | | |
| widget_layout | JSONB | | Widget grid configuration |
| widget_themes | JSONB | | Per-widget theme overrides |
| created_at | TIMESTAMPTZ | NOW() | |
| updated_at | TIMESTAMPTZ | NOW() | |

### ap_actors
| Column | Type | Default | Notes |
|--------|------|---------|-------|
| id | UUID PK | gen_random_uuid() | |
| user_id | UUID FK→users | | ON DELETE CASCADE |
| username | TEXT | | |
| domain | TEXT | 'bytescape.social' | |
| public_key | TEXT | | Ed25519 |
| also_known_as | JSONB | '[]' | Migration 021 |
| inbox_count | INTEGER | 0 | |
| outbox_count | INTEGER | 0 | |
| followers_count | INTEGER | 0 | |
| following_count | INTEGER | 0 | |
| created_at | TIMESTAMPTZ | NOW() | |
| UNIQUE(username, domain) | | | |

### posts
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | ON DELETE CASCADE |
| source | TEXT | 'bytescape', 'bluesky', 'mastodon' |
| source_url | TEXT | URL to original |
| ap_object_id | TEXT | UNIQUE, ActivityPub object ID |
| content | JSONB | Structured content blocks |
| content_type | TEXT | 'microblog', 'article', 'event' |
| community | TEXT | |
| reply_parent_id | UUID FK→posts | Self-referential for threads |
| visibility | TEXT | 'public', 'followers', 'friends' |
| original_ts | TIMESTAMPTZ | Timestamp from source |
| imported_at | TIMESTAMPTZ | |
| is_imported | BOOLEAN | |
| import_session_id | UUID FK→import_sessions | |
| likes_count | INTEGER | |
| shares_count | INTEGER | |
| replies_count | INTEGER | |
| created_at | TIMESTAMPTZ | |

### media
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| post_id | UUID FK→posts | ON DELETE CASCADE |
| user_id | UUID FK→users | Added migration 015 |
| storage_url | TEXT | S3 or local path |
| thumbnail_url | TEXT | |
| mime_type | TEXT | |
| width | INTEGER | |
| height | INTEGER | |
| alt_text | TEXT | |
| location_lat | DOUBLE | |
| location_lng | DOUBLE | |
| taken_at | TIMESTAMPTZ | |
| file_size | BIGINT | |
| content_hash | TEXT | |
| created_at | TIMESTAMPTZ | |

### follows (outgoing)
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| follower_id | UUID FK→users | |
| followed_actor | TEXT | URL or handle |
| follow_type | TEXT | 'person', 'hashtag', 'feed' |
| label | TEXT | |
| ap_kind | TEXT | |
| status | TEXT | 'pending', 'accepted' |
| UNIQUE(follower_id, followed_actor) | | |

### followers (incoming AP)
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| actor_id | TEXT | Remote actor URL |
| inbox_url | TEXT | For delivery |
| user_id | UUID FK→users | |
| accepted | BOOLEAN | |
| UNIQUE(actor_id, user_id) | | |

### linked_accounts
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| platform | TEXT | 'bluesky', 'mastodon', 'lemmy' |
| account_id | TEXT | Handle or instance account |
| access_token | TEXT | Encrypted or plain |
| token_metadata | JSONB | Expiry, scope, refresh token |
| handle | TEXT | |
| avatar_url | TEXT | |
| created_at | TIMESTAMPTZ | |

### subscriptions
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| category | TEXT | |
| value | TEXT | |
| source | TEXT | 'hashtag', 'feed', 'community' |
| active | BOOLEAN | |
| updated_at | TIMESTAMPTZ | Migration 003 |

### wall_posts
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users (owner) | |
| author_id | UUID FK→users | |
| content | TEXT | |
| created_at | TIMESTAMPTZ | |

### reactions
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| post_id | UUID FK→posts | |
| event_id | UUID FK→events | |
| reaction_type | TEXT | 'like', 'emoji' |
| emoji | TEXT | '👍', '❤️' |
| metadata | JSONB | Migration 012 |
| created_at | TIMESTAMPTZ | |

### events
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | received_by |
| ap_object_id | TEXT | UNIQUE |
| name | TEXT | |
| content | TEXT | |
| content_html | TEXT | |
| start_time | TIMESTAMPTZ | |
| end_time | TIMESTAMPTZ | |
| location | JSONB | name, address, lat, lng |
| attributed_to | TEXT | |
| picture_url | TEXT | |
| source | TEXT | 'mobilizon', 'gancio' |
| source_url | TEXT | |
| imported | BOOLEAN | |
| created_at | TIMESTAMPTZ | |

### event_rsvps
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| event_id | UUID FK→events | ON DELETE CASCADE |
| user_id | UUID FK→users | |
| status | TEXT | 'going', 'maybe', 'not_going' |
| created_at | TIMESTAMPTZ | |

### event_comments
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| event_id | UUID FK→events | ON DELETE CASCADE |
| user_id | UUID FK→users | |
| content | TEXT | |
| created_at | TIMESTAMPTZ | |

### delivery_queue
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| activity | JSONB | ActivityPub activity |
| inbox_url | TEXT | |
| retries | INTEGER | 0 |
| max_retries | INTEGER | 5 |
| last_error | TEXT | |
| status | TEXT | 'pending', 'delivered', 'failed' |
| next_retry_at | TIMESTAMPTZ | |

### import_sessions
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| source | TEXT | 'google_takeout' |
| status | TEXT | 'pending', 'processing', 'completed', 'error' |
| total_posts | INTEGER | |
| imported_posts | INTEGER | |
| total_media | INTEGER | |
| imported_media | INTEGER | |
| error_message | TEXT | |

### rss_feed_items
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| subscription_id | UUID FK→subscriptions | |
| title | TEXT | |
| url | TEXT | |
| content | TEXT | |
| published_at | TIMESTAMPTZ | |
| created_at | TIMESTAMPTZ | |

### matrix_events
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| room_id | TEXT | |
| event_type | TEXT | |
| sender | TEXT | |
| content_json | JSONB | |
| origin_server_ts | BIGINT | |
| stream_position | BIGINT | |

### matrix_room_members
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| room_id | TEXT | |
| user_id | TEXT | Matrix user ID |
| membership | TEXT | 'join', 'invite', 'leave' |

### chat_messages (Bluesky DMs)
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| conversation_id | TEXT | |
| message_id | TEXT | |
| sender_did | TEXT | |
| text | TEXT | |
| created_at | TIMESTAMPTZ | |

### chat_profiles
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| did | TEXT | UNIQUE |
| handle | TEXT | |
| display_name | TEXT | |
| avatar_url | TEXT | |
| last_updated | TIMESTAMPTZ | |

### forum_topics
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| title | TEXT | |
| content | TEXT | |
| content_html | TEXT | |
| tags | TEXT[] | |
| community | TEXT | |
| pinned | BOOLEAN | |
| locked | BOOLEAN | |
| reply_count | INTEGER | |
| view_count | INTEGER | |
| last_reply_at | TIMESTAMPTZ | |

### forum_replies
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| topic_id | UUID FK→forum_topics | |
| user_id | UUID FK→users | |
| content | TEXT | |
| content_html | TEXT | |
| parent_reply_id | UUID FK→forum_replies | Threaded replies |

### exchange_listings
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| user_id | UUID FK→users | |
| title | TEXT | |
| description | TEXT | |
| listing_type | TEXT | 'offer', 'want' |
| category | TEXT | |
| price_cents | BIGINT | |
| currency | TEXT | |
| location | TEXT | |
| tags | TEXT[] | |
| image_urls | TEXT[] | |
| status | TEXT | 'active', 'sold', 'deleted' |

### exchange_messages
| Column | Type | Notes |
|--------|------|-------|
| id | UUID PK | |
| listing_id | UUID FK→exchange_listings | |
| sender_id | UUID FK→users | |
| recipient_id | UUID FK→users | |
| content | TEXT | |
| read | BOOLEAN | |

## Key Indexes

- `posts(user_id)`, `posts(original_ts DESC)`, `posts(source)`, `posts(content_type)`
- `media(post_id)`
- `follows(follower_id)`, `followers(user_id)`
- `delivery_queue(status)` WHERE pending, `delivery_queue(next_retry_at)` WHERE not null
- `ap_actors(user_id)`
- `forum_topics(community)`, `forum_topics(created_at DESC)`
- `exchange_listings(category, listing_type, status, created_at DESC)`
