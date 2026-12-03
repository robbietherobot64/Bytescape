use super::*;
use crate::ap::testutil::{connect_pool, unique};

/// A code that passes `is_valid` but loses the consume race (or is deactivated
/// between check and consume) must reject the signup, not silently proceed.
#[tokio::test]
async fn consume_fails_closed_when_code_already_used() {
    let Some(pool) = connect_pool().await else {
        return;
    };
    let code = unique();
    sqlx::query("INSERT INTO invite_codes (code, max_uses, is_active) VALUES ($1, 1, true)")
        .bind(&code)
        .execute(&pool)
        .await
        .unwrap();
    let u1 = uuid::Uuid::new_v4();
    let u2 = uuid::Uuid::new_v4();
    InviteCodeRow::validate_and_consume(&pool, &code, u1)
        .await
        .unwrap();
    let err = InviteCodeRow::validate_and_consume(&pool, &code, u2)
        .await
        .unwrap_err();
    assert!(matches!(err, crate::error::AppError::BadRequest(_)));
    sqlx::query("DELETE FROM invite_codes WHERE code = $1")
        .bind(&code)
        .execute(&pool)
        .await
        .ok();
}
