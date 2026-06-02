# Sprint 33 — Widget Grid Recovery

**Target:** `frontend-executor` | **Directory:** `bytescape-frontend/`

## Background

The widget grid has regressed significantly. The root cause is likely the `react-grid-layout/legacy` import path — react-grid-layout v2.2.3 (as declared in package.json) doesn't export a `/legacy` subpath. This breaks the entire grid: no resize handles, no proper drag, new widgets glue to (0,0) instead of auto-positioning. User also wants up/down arrow buttons removed (drag/drop only), and list widget text overflow fixed.

## Required Changes

### 1. Fix react-grid-layout import (root cause of resize + drag issues)

**File:** `src/components/profile/ProfileGrid.tsx:2-3`

The `/legacy` subpath doesn't exist in react-grid-layout v2.2.3. Change to direct imports:

```typescript
// BEFORE:
import { Responsive as ResponsiveGridLayout, WidthProvider } from 'react-grid-layout/legacy';
import type { Layout } from 'react-grid-layout/legacy';

// AFTER:
import { Responsive, WidthProvider } from 'react-grid-layout';
import type { Layout } from 'react-grid-layout';
```

Then update the usage on line 14:
```typescript
// BEFORE:
const GridLayout = WidthProvider(ResponsiveGridLayout);
// AFTER:
const GridLayout = WidthProvider(Responsive);
```

This will restore proper drag, resize handles, and collision detection.

### 2. Remove up/down arrow buttons

**File:** `src/components/profile/ProfileGrid.tsx:105-148`

Delete the ▲ ▼ arrow buttons (lines 119-134). Keep only config (📝), theme (⚙), and delete (×) buttons. Also remove the `onMoveWidget` prop from the Props interface (line 24). Remove the `canMoveUp`/`canMoveDown` variables.

The widget controls in edit mode should look like:
```typescript
{editing && (
  <div className="widget-controls">
    {widget.widget_type === 'profile_header' && profile.is_own_profile && (
      <button className="widget-control-btn widget-control-config" onClick={...} title="Configure sections">📝</button>
    )}
    <button className="widget-control-btn" onClick={() => onOpenThemeEditor?.(widget.id)} title="Theme settings">⚙</button>
    <button className="widget-control-btn widget-control-delete" onClick={() => onDeleteWidget?.(widget.id)} title="Delete widget">×</button>
  </div>
)}
```

### 3. Fix new widget auto-positioning

**File:** `src/screens/ProfileScreen.tsx:146-158`

Currently new widgets hardcode `x: 0, y: 0`. After fixing the import, react-grid-layout will respect `compactType={null}` and `preventCollision={true}`, but we still need to find the next available Y position. Replace:

```typescript
const handleAddWidget = (type: WidgetType) => {
  const nextY = findNextAvailableY(layout, 4); // 4 = default width
  const newWidget: Widget = {
    id: `${type}_${Date.now()}`,
    widget_type: type,
    x: 0,
    y: nextY,
    w: 4,
    h: 15,
    data: {},
    theme_id: 'default',
  };
  setLayout(prev => [...prev, newWidget]);
};
```

Add a helper function at the top of the file (or inline):
```typescript
function findNextAvailableY(widgets: Widget[], colWidth: number): number {
  if (widgets.length === 0) return 0;
  // Find the bottom-most occupied position
  let maxBottom = 0;
  for (const w of widgets) {
    const bottom = w.y + w.h;
    if (bottom > maxBottom) maxBottom = bottom;
  }
  return maxBottom;
}
```

### 4. Fix username overflow in Friends/Following widgets

**File:** `src/components/profile/ProfileSidebarLeft.tsx` and `ProfileSidebarRight.tsx`

These components render the friend/following lists. Add CSS truncation. Find the username/name element and add `overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%;` or use a CSS class.

If the components don't exist as separate files, check the widget rendering inline.

**CSS addition to `src/styles.css`:**
```css
.widget-card .friend-name,
.widget-card .following-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}
```

## Files to Modify

| File | Change |
|------|--------|
| `components/profile/ProfileGrid.tsx:2-3,14` | Fix import from `react-grid-layout/legacy` to `react-grid-layout` |
| `components/profile/ProfileGrid.tsx:24` | Remove `onMoveWidget` prop from Props interface |
| `components/profile/ProfileGrid.tsx:96-97` | Remove `canMoveUp`/`canMoveDown` variables |
| `components/profile/ProfileGrid.tsx:119-134` | Remove ▲ ▼ arrow buttons |
| `screens/ProfileScreen.tsx:146-158` | Fix `handleAddWidget` to calculate next available Y position |
| `components/profile/ProfileSidebarLeft.tsx` or inline | Add CSS class for username truncation |
| `components/profile/ProfileSidebarRight.tsx` or inline | Add CSS class for username truncation |
| `styles.css` | Add `.friend-name` and `.following-name` truncation rules |

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run build
```

### Manual verification:
1. Navigate to Profile tab → widget grid loads (no white screen)
2. Click Edit → drag a widget → it moves freely
3. Click Edit → resize handle visible → drag to resize
4. Add new widget → it appears at bottom of grid, not (0,0)
5. Verify no ▲ ▼ arrows in edit mode
6. Narrow the browser → verify usernames in friends/following widgets truncate with `...`

## Boundaries

- Do NOT touch backend code
- Do NOT change widget layout data format
- Do NOT add new widget types
- Do NOT touch events, chat, or feed components

## Post-Sprint Handoff

Update kanban cards BS-64 (legacy import), BS-63 (arrows), BS-88 (resize), BS-89 (auto-position), BS-80 (username overflow) to Done.
