# Sprint 1: Refresh Token Rotation

**Sprint Number:** 1 (new series)
**Target:** `bytescape-server/src/auth/` + database
**Agent:** backend-executor
**Date:** 2026-05-31

---

## Background Context

The current auth system uses **30-day static JWTs** — once issued, tokens cannot be revoked until expiry. This is a security risk: if a token is compromised, there's no way to invalidate it.

The architecture decision specifies **refresh token rotation**:
- Access tokens: short-lived (15 minutes)
- Refresh tokens: long-lived (30 days), stored in database with rotation

### Current State

**Files:**
- `bytescape-server/src/auth.rs` — flat auth module with `create_token()` (30-day expiry), `validate_token()`, `hash_password()`, `verify_password()`
- `bytescape-server/src/db/users.rs` — `User` model, `create_user`, `get_user_by_email`
- `bytescape-server/src/api/auth.rs` — `POST /api/auth/signup`, `POST /api/auth/login` endpoints
- Database: no `refresh_tokens` table exists

### Relevant Architecture Decisions

- **Session Management:** 15-minute access tokens + 30-day refresh tokens in DB + rotation on every refresh
- **Refresh tokens stored in `refresh_tokens` table** (id, user_id, token_hash, created_at, expires_at, revoked)
- **Every refresh generates a new token, invalidates the old one**
- No Redis dependency — DB lookup is acceptable for refresh frequency

---

## Required Changes

### 1. Create `refresh_tokens` database table

**File:** New migration `migrations/017_refresh_tokens.sql`

```sql
CREATE TABLE refresh_tokens (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash  TEXT NOT NULL UNIQUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at  TIMESTAMPTZ NOT NULL,
    revoked     BOOLEAN NOT NULL DEFAULT FALSE,
    revoked_at  TIMESTAMPTZ,
    family_id   UUID NOT NULL DEFAULT gen_random_uuid()
);

CREATE INDEX idx_refresh_tokens_user_id ON refresh_tokens(user_id);
CREATE INDEX idx_refresh_tokens_family ON refresh_tokens(family_id);
CREATE INDEX idx_refresh_tokens_expires ON refresh_tokens(expires_at) WHERE revoked = FALSE;
```

**Notes:**
- `family_id` groups rotated tokens — allows detecting token reuse attacks
- `token_hash` stores SHA-256 hash of the raw token (never stores raw token)
- `expires_at` = `NOW() + 30 days`
- Tokens older than 30 days auto-expire via query filter

### 2. Create `src/auth/refresh_token.rs` module

**File:** `bytescape-server/src/auth/refresh_token.rs`

```rust
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use chacha20poly1305::XChaCha20Poly1305;
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};

pub struct RefreshTokenManager {
    db: Pool<Postgres>,
}

impl RefreshTokenManager {
    /// Generate a new refresh token, hash it, store in DB
    pub async fn create(&self, user_id: Uuid) -> Result<(String, Uuid)> {
        // Generate 32 bytes of random data
        let raw = generate_token();
        let hash = hash_token(&raw);
        let family_id = Uuid::new_v4();
        let expires_at = Utc::now() + Duration::days(30);

        sqlx::query!(
            r#"
            INSERT INTO refresh_tokens (user_id, token_hash, family_id, expires_at)
            VALUES ($1, $2, $3, $4)
            "#,
            user_id,
            hash,
            family_id,
            expires_at
        )
        .execute(&self.db)
        .await?;

        Ok((raw, family_id))
    }

    /// Validate a refresh token: check hash, not expired, not revoked
    pub async fn validate(&self, raw_token: &str) -> Result<RefreshTokenRecord> {
        let hash = hash_token(raw_token);
        let record = sqlx::query_as!(
            RefreshTokenRecord,
            r#"
            SELECT id, user_id, family_id, expires_at, revoked
            FROM refresh_tokens
            WHERE token_hash = $1
            "#,
            hash
        )
        .fetch_optional(&self.db)
        .await?
        .ok_or(AuthError::InvalidToken)?;

        if record.revoked {
            return Err(AuthError::TokenRevoked);
        }
        if record.expires_at < Utc::now() {
            return Err(AuthError::TokenExpired);
        }

        Ok(record)
    }

    /// Look up username for a user_id (used after token validation)
    pub async fn get_username(&self, user_id: Uuid) -> Result<String> {
        let user = sqlx::query_scalar!("SELECT username FROM users WHERE id = $1", user_id)
            .fetch_optional(&self.db)
            .await?
            .ok_or(AuthError::UserNotFound)?;
        Ok(user)
    }

    /// Rotate: revoke old token, issue new one in same family
    pub async fn rotate(&self, raw_token: &str) -> Result<(String, Uuid)> {
        let old = self.validate(raw_token).await?;

        // Revoke all tokens in this family (prevents reuse attacks)
        sqlx::query!(
            "UPDATE refresh_tokens SET revoked = TRUE, revoked_at = NOW() WHERE family_id = $1",
            old.family_id
        )
        .execute(&self.db)
        .await?;

        // Issue new token in same family
        self.create_with_family(old.user_id, old.family_id).await
    }

    /// Revoke all tokens for a user (logout everywhere)
    pub async fn revoke_all_for_user(&self, user_id: Uuid) -> Result<()> {
        sqlx::query!(
            "UPDATE refresh_tokens SET revoked = TRUE, revoked_at = NOW() WHERE user_id = $1 AND revoked = FALSE",
            user_id
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }
}

fn generate_token() -> String {
    let bytes: [u8; 32] = rand::random();
    base64url::encode(&bytes)
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    format!("{:x}", hasher.finalize())
}
```

### 3. Add `AuthTokenResponse` for token endpoint

**File:** `bytescape-server/src/auth.rs` (extend existing)

```rust
#[derive(Serialize)]
pub struct AuthTokenResponse {
    pub access_token: String,   // short-lived (15 min)
    pub refresh_token: String,  // long-lived (30 days), rotated on use
    pub expires_in: u64,        // 900 (15 minutes)
    pub token_type: &'static str, // "Bearer"
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

 pub async fn refresh_tokens(
    State(db): State<PgPool>,
    Json(req): Json<RefreshRequest>,
) -> Result<Json<AuthTokenResponse>, AuthError> {
    let manager = RefreshTokenManager { db };
    let record = manager.validate(&req.refresh_token).await?;
    let username = manager.get_username(record.user_id).await?;
    let new_access = create_access_token(record.user_id, username);
    let (new_refresh, _family) = manager.rotate(&req.refresh_token).await?;

    Ok(Json(AuthTokenResponse {
        access_token: new_access,
        refresh_token: new_refresh,
        expires_in: 900,
        token_type: "Bearer",
    }))
}
```

### 4. Modify `create_token()` to short-lived access tokens

**File:** `bytescape-server/src/auth.rs`

```rust
pub fn create_token(user_id: Uuid, username: &str) -> String {
    let claims = Claims {
        sub: user_id.to_string(),
        username: username.to_string(),
        iat: Utc::now().timestamp(),
        exp: Utc::now().timestamp() + 900, // 15 minutes
    };
    let key = read_secret_key();
    encode(&HEADER, &claims, &key)
}
```

### 5. Register `POST /api/auth/refresh` endpoint

**File:** `bytescape-server/src/api/auth.rs`

```rust
pub async fn refresh(
    State(db): State<PgPool>,
    Json(req): Json<RefreshRequest>,
) -> Result<Json<AuthTokenResponse>, AuthError> {
    // ... implementation in auth module
}
```

Register the route in `api/mod.rs`:
```rust
router.route("/auth/refresh", post(auth::refresh));
```

### 6. Update `POST /api/auth/login` to return both tokens

**File:** `bytescape-server/src/api/auth.rs` — `login` handler

Current behavior: returns `{ token: "..." }`
New behavior: returns `{ access_token, refresh_token, expires_in, token_type }`

---

## Files to Modify

| File | Change |
|------|--------|
| `migrations/017_refresh_tokens.sql` | **NEW** — create refresh_tokens table |
| `src/auth/mod.rs` | **NEW** — convert `auth.rs` to module with `refresh_token.rs` submodule |
| `src/auth/refresh_token.rs` | **NEW** — RefreshTokenManager struct + methods |
| `src/auth/jwt.rs` | **NEW** — extracted JWT logic from auth.rs |
| `src/auth/password.rs` | **NEW** — extracted password hashing |
| `src/api/auth.rs` | **MODIFY** — login returns both tokens, add refresh endpoint |
| `src/api/mod.rs` | **MODIFY** — register `POST /auth/refresh` route |
| `src/main.rs` | **MODIFY** — mount auth module |

---

## Verification

```bash
# 1. Run migrations
cd bytescape-server && cargo sqlx migrate run

# 2. Build
cargo build 2>&1 | grep -v "warning: unused"

# 3. Test flow
# - Signup: POST /api/auth/signup → returns { access_token, refresh_token, ... }
# - Wait 16 minutes (access expired)
# - Call POST /api/auth/refresh with old refresh_token
# - Verify: new access_token returned, old refresh_token revoked
# - Call POST /api/auth/refresh with old refresh_token again → should fail (revoked)

# 4. Run tests
cargo test --lib 2>&1 | tail -20
```

---

## Boundaries

**Do NOT:**
- Change the JWT validation logic for ActivityPub HTTP Signatures (separate system)
- Add Redis — DB-only for refresh tokens
- Change the 30-day token format for existing users (they get new system on next login)
- Modify the `users` table schema
- Add refresh token support to OAuth-linked accounts (separate concern)

---

## Post-Sprint Handoff

After sprint, update ROADMAP.md:
- Move "Refresh token rotation" from "Upcoming" to "Completed"
- Add note: "Sprint 1 — Refresh token rotation (15-min access + 30-day refresh in DB, rotation on use)"
