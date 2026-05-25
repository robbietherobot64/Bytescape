# Sprint 19a — Widget Grid Coordinates (Backend)

**Target:** `bytescape-server/` (backend-executor)

---

## Background

Sprint 18a stored widget layouts with `col_span` (flow grid). Sprint 19 switches to a fixed-position grid system (like Wix/react-grid-layout) where each widget has absolute `x, y, w, h` coordinates.

## Required Changes

### 1. Update `WidgetConfig` struct

**File:** `src/api/profile.rs`

Replace `col_span: u8` with `x, y, w, h: u8`:

```rust
#[derive(Debug, Serialize, Deserialize)]
struct WidgetConfig {
    id: String,
    widget_type: String,
    x: u8,
    y: u8,
    w: u8,
    h: u8,
    data: serde_json::Value,
    theme_id: String,
}
```

This is a breaking change for any existing `widget_layout` JSON stored in the DB. Since the app is pre-launch, existing test data will simply fail deserialization and fall back to the default layout (which is generated client-side when `widget_layout` is empty or unparseable).

### 2. Update `build_profile_response` to handle parse failures gracefully

**File:** `src/api/profile.rs`

When deserializing `user.widget_layout`, if it fails (e.g., old `col_span` format), log a warning and return empty Vec `[]` instead of erroring. The frontend will generate the default layout.

```rust
let widget_layout: Vec<WidgetConfig> = serde_json::from_value(user.widget_layout.clone())
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to parse widget_layout for {}: {}", user.username, e);
        vec![]
    });
```

Same for `widget_themes`.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/api/profile.rs` | Replace `col_span` with `x/y/w/h` in `WidgetConfig`; add graceful parse fallback in `build_profile_response` |

## Verification

`cargo check` must pass with zero errors.

## Boundaries

- No migration needed — old widget_layout JSON will gracefully fail to parse and return `[]`
- No new endpoints

## Post-Sprint Handoff

After passing `cargo check`, hand off to frontend executor for Sprint 19b.
