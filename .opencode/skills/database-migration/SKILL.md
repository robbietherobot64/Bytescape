---
name: database-migration
description: Create and run PostgreSQL migrations using sqlx — naming conventions, safe patterns, rollback strategy
---

# Database Migration Pattern

## Creating a migration

```bash
cd bytescape-server
sqlx migrate add <description>
```

This creates `migrations/<timestamp>_<description>.sql`.

## Writing the SQL

Follow this template:

```sql
-- migration name: add_chat_profiles
-- purpose: create profiles for chat participants

CREATE TABLE IF NOT EXISTS chat_profiles (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    display_name TEXT NOT NULL DEFAULT '',
    avatar_url TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_chat_profiles_user_id ON chat_profiles(user_id);
```

## Rules

- Use `CREATE TABLE IF NOT EXISTS` / `ADD COLUMN IF NOT EXISTS` — migrations must be idempotent
- Always create indexes for foreign key columns
- Use `TIMESTAMPTZ` for timestamps, not bare `TIMESTAMP`
- Use `UUID` for primary keys, not `SERIAL`
- Wrap transactional changes in `BEGIN` / `COMMIT` (sqlx migrates each file in a transaction by default)

## Running migrations

```bash
cd bytescape-server
DATABASE_URL=postgres://... cargo run
```

Migrations run automatically on startup via `src/main.rs`.

## Rollback

sqlx doesn't support down migrations. To revert:
1. Write a new migration that reverses the change (e.g., `DROP TABLE IF EXISTS chat_profiles`)
2. Apply it
