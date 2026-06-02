---
name: react-widget
description: Build profile widgets following Bytescape conventions — lifecycle, theme, events, CSS rules
---

# React Widget Pattern

## Widget component signature

```typescript
import type { Widget, ProfileData } from '../../../utils/api';

interface WidgetProps {
  widget: Widget;
  profile: ProfileData;
  isEditing: boolean;
  onUpdate: (widgetId: string, data: Record<string, unknown>) => void;
}

export default function MyWidget({ widget, profile, isEditing, onUpdate }: WidgetProps) {
  // ...
}
```

## Theme system

Read the active theme:

```typescript
const theme = widget.theme || 'terminal';
```

Theme CSS classes are applied via `theme` CSS var on `.widget-body`. Styles go in `styles.css` scoped to `.widget-my-widget .widget-body`.

## Event bus

Fire custom events on `window`:

```typescript
window.dispatchEvent(new CustomEvent('bytescape:openInterests'));
```

Listen with `useEffect`:

```typescript
useEffect(() => {
  const handler = () => { /* ... */ };
  window.addEventListener('bytescape:openInterests', handler);
  return () => window.removeEventListener('bytescape:openInterests', handler);
}, []);
```

## CSS rules

- ALL widget styles go in `src/styles.css` — no CSS modules or inline styles
- Scope selectors under `.widget-<name>` class on the wrapper
- Use CSS variables for theme colors:

```css
.widget-my-widget .widget-body {
  background: var(--widget-bg, #fff);
  color: var(--widget-text, #000);
}
```

## react-grid-layout compatibility

- Default widget dimensions: `w: 4, h: 6`
- Set `static: false` by default for edit-mode dragging
- Use `compactType: null` + `preventCollision: true` to keep widget positions
