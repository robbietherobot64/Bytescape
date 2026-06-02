---
name: rust-axum-handler
description: Write axum HTTP handlers following Bytescape conventions — error types, DB access, JSON responses, auth extraction
---

# Axum Handler Pattern

## Handler function signature

```rust
use axum::{Json, Extension, extract::{Path, Query}};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::db::Pool;

pub async fn my_handler(
    Extension(pool): Extension<Pool>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<MyResponse>, AppError> {
    // ...
}
```

## Error handling

- Return `Result<Json<T>, AppError>` from every handler
- `AppError` auto-converts to JSON via its `IntoResponse` impl
- Use `map_err` or `?` to propagate; AppError implements From for common error types
- Never use `.unwrap()` in production handlers

## DB queries

```rust
let row = sqlx::query_as::<_, MyRow>(
    "SELECT id, name FROM my_table WHERE user_id = $1"
)
.bind(user.id)
.fetch_optional(&*pool)
.await?
.ok_or(AppError::NotFound)?;
```

## JSON response shape

```rust
#[derive(Serialize)]
pub struct MyResponse {
    pub id: Uuid,
    pub name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

## Route registration

Add to `src/api/mod.rs`:

```rust
.route("/api/my-endpoint", get(api::my_module::my_handler))
```

## Auth

- `AuthUser` is injected via `Extension` when the route is behind the auth middleware
- Routes for unauthenticated access use `Option<AuthUser>`:

```rust
Extension(user): Extension<Option<AuthUser>>,
```
