# Sprint 31 — Restore Correct Field Visibility Data Model

**Target:** Frontend only — fix `WidgetProfileHeader.tsx` data model bug

---

## Background

The previous "fix" changed the profile header widget to store field visibility in `widget.data.active_fields` (a `Set<string>`), but this is completely separate from the `custom_profile_fields` JSONB array (introduced in Sprint 24) which uses `.visible` boolean flags.

**Result:** Checkboxes update `widget.data` which is never read by the view mode. View mode reads `profile.custom_profile_fields` which is never updated by the checkboxes. Clicking does nothing.

**Additional bug:** The config panel appears below the entire widget instead of directly under the 📝 button because the `btnRect` from `getBoundingClientRect()` is from the widget card, not the button itself.

---

## Required Changes

### 1. Revert to `custom_profile_fields` as the single source of truth

Remove all references to `widget.data.active_fields`. Use `profile.custom_profile_fields` / `editForm.custom_profile_fields` exclusively, as in the original Sprint 29 implementation.

### 2. Add `configBtnRef` for precise panel positioning

In `ProfileGrid.tsx`, the 📝 button should pass its own rect, not the whole widget's rect.

### 3. Fix the toggle function to update the correct data structure

`toggleField` should update `editForm.custom_profile_fields` (or `profile.custom_profile_fields` in view mode), not `widget.data`.

### 4. Keep the floating portal panel

The portal approach is correct. Just fix the data flow and position.

---

## Implementation

### File: `src/components/profile/widgets/WidgetProfileHeader.tsx`

```tsx
// ==== Types ====
interface CustomProfileField {
  field_key: string;
  label?: string;
  content?: string;
  visible: boolean;
}

interface Props {
  widget: Widget;
  profile: ProfileData;
  editing: boolean;
  editForm?: Record<string, unknown>;
  onEditFormChange?: (form: Record<string, unknown>) => void;
}

// ==== Defaults ====
const DEFAULT_FIELDS: CustomProfileField[] = [
  { field_key: 'bio',               visible: true  },
  { field_key: 'location',          visible: false },
  { field_key: 'hometown',          visible: false },
  { field_key: 'birthday',          visible: true  },
  { field_key: 'age',               visible: false },
  { field_key: 'website',           visible: false },
  { field_key: 'pronouns',          visible: false },
  { field_key: 'relationship_status', visible: false },
  { field_key: 'education',         visible: false },
  { field_key: 'occupation',        visible: false },
  { field_key: 'interests',         visible: true  },
  { field_key: 'stats',             visible: true  },
];

const FIELD_LABELS: Record<string, string> = {
  bio: 'About Me',
  location: 'Location',
  hometown: 'Hometown',
  birthday: 'Birthday',
  age: 'Age',
  website: 'Website',
  pronouns: 'Pronouns',
  relationship_status: 'Relationship',
  education: 'Education',
  occupation: 'Occupation',
  interests: 'Interests',
  stats: 'Stats',
};

// Per-field label → content source mapping
const BUILT_IN_DEFS = [
  { key: 'bio',            db: 'bio' },
  { key: 'location',       db: 'location' },
  { key: 'hometown',       db: null },
  { key: 'birthday',       db: 'birthday' },
  { key: 'age',            db: 'birthday' },
  { key: 'website',        db: 'website' },
  { key: 'pronouns',       db: 'pronouns' },
  { key: 'relationship_status', db: 'relationship_status' },
  { key: 'education',      db: null },
  { key: 'occupation',     db: 'occupation' },
  { key: 'interests',      db: 'interests' },
];

// === Helpers ================================================
function ageFromBirthday(birthday: string | null | undefined): number | null { ... }
function fmtBirthday(birthday: string | null | undefined): string { ... }
function buildActiveFields(saved: CustomProfileField[] | undefined): CustomProfileField[] {
  if (!saved || saved.length === 0) return DEFAULT_FIELDS;
  const map = new Map(saved.map(f => [f.field_key, f]));
  // ensure every built-in exists
  BUILTIN_DEFS.forEach(def => {
    if (!map.has(def.key)) {
      map.set(def.key, { field_key: def.key, visible: false });
    }
  });
  return Array.from(map.values());
}
function Markdown({ children }: { children: string }) { ... }

// === Component ==============================================
export default function WidgetProfileHeader({ widget, profile, editing, editForm, onEditFormChange }: Props) {
  const avatarRef   = useRef<HTMLInputElement>(null);
  const headerRef   = useRef<HTMLInputElement>(null);
  const bioRef      = useRef<HTMLTextAreaElement>(null);
  const contentRef  = useRef<HTMLDivElement>(null);
  const [measuredH, setMeasuredH] = useState(0);
  const [showConfig, setShowConfig] = useState(false);
  const [panelPos, setPanelPos] = useState({ top: 0, left: 0, width: 0 });
  const configBtnRef = useRef<HTMLButtonElement | null>(null);

  // ResizeObserver (keep existing)
  ...

  // Compute active fields from profile / editForm
  const sourceFields = editing && editForm && editForm.custom_profile_fields
    ? (editForm.custom_profile_fields as CustomProfileField[])
    : profile.custom_profile_fields;
  const activeFields = useMemo(() => buildActiveFields(sourceFields as CustomProfileField[]), [sourceFields]);
  const visibleFields = activeFields.filter(f => f.visible);

  // Profile data
  const displayName = editing && editForm ? (editForm.display_name as string || '') : profile.display_name;
  const bio         = editing && editForm ? (editForm.bio as string || '')         : profile.bio;
  const avatarUrl   = editing && editForm ? (editForm.avatar_url as string || profile.avatar_url || '') : profile.avatar_url || '';
  const headerUrl   = editing && editForm ? (editForm.header_url as string || profile.header_url || '') : profile.header_url || '';

  // ---- Toggle visibility ----
  function toggleField(key: string) {
    const updated = activeFields.map(f =>
      f.field_key === key ? { ...f, visible: !f.visible } : f
    );
    onEditFormChange?.({ ...editForm, custom_profile_fields: updated });
  }

  // ---- Custom field CRUD ----
  function addCustom() { ... }
  function updateCustom(key: string, patch: Partial<CustomProfileField>) { ... }
  function removeCustom(key: string) { ... }

  // ---- Render field content ----
  function renderFieldContent(f: CustomProfileField): React.ReactNode | null {
    // bio
    if (f.field_key === 'bio') { ... }
    // built-in fields with no DB → editable
    if (['hometown','education'].includes(f.field_key)) {
      return editing && editForm
        ? <textarea value={f.content || ''} onChange={e => updateCustom(f.field_key, { content: e.target.value })} ... />
        : f.content ? <span>{f.content}</span> : null;
    }
    // custom field
    if (f.field_key.startsWith('custom_')) {
      if (editing && editForm) {
        return (
          <>
            <input value={f.label || ''} onChange={e => updateCustom(f.field_key, { label: e.target.value })} ... />
            <textarea value={f.content || ''} onChange={e => updateCustom(f.field_key, { content: e.target.value })} ... />
          </>
        );
      }
      return <>{f.label && <strong>{f.label}: </strong>}{f.content && <Markdown>{f.content}</Markdown>}</>;
    }
    // standard built-in
    switch (f.field_key) { ... }
  }

  // === Event listener for config button ===
  useEffect(() => {
    const handler = (e: Event) => {
      const evt = e as CustomEvent;
      if (evt.detail?.widgetId === widget.id) {
        if (evt.detail?.btnRect) {
          const r = evt.detail.btnRect as DOMRect;
          setPanelPos({
            top: r.bottom + window.scrollY + 4,
            left: r.left + window.scrollX,
            width: Math.max(r.width, 280),
          });
        }
        setShowConfig(prev => !prev);
      }
    };
    window.addEventListener('profile:toggle-config', handler);
    return () => window.removeEventListener('profile:toggle-config', handler);
  }, [widget.id]);

  // === RENDER =================================================
  const isOwn = profile.is_own_profile;
  const canEdit = editing && isOwn;

  return (
    <div ref={contentRef}>
      <div className="widget-profile-header" style={{ position:'relative', width:'100%', height:'100%', display:'flex', flexDirection:'column' }}>
        {/* Banner ... */}

        {/* Content */}
        <div style={{ position:'relative', zIndex:1, padding:'16px', background:'linear-gradient(to top, rgba(0,0,0,0.85) 0%, rgba(0,0,0,0.4) 60%, transparent 100%)', color:'#fff' }}>
          {/* Name + Handle */}
          <h2 style={{ margin:0 }}>{canEdit ? <input value={displayName} onChange={e => onEditFormChange?.({...editForm, display_name:e.target.value})} ... /> : displayName}</h2>
          <div>@{profile.username}</div>

          {/* Avatar + visible fields */}
          <div style={{ display:'flex', gap:'20px' }}>
            {/* Avatar */}
            <div>...avatar...</div>

            {/* Fields */}
            <div style={{ flex:1, minWidth:0 }}>
              {visibleFields.map(f => (
                <div key={f.field_key}>
                  {/* Edit mode: show editable content */}
                  {canEdit && renderFieldContent(f)}
                  {/* View mode: show rendered content */}
                  {!canEdit && renderFieldContent(f)}
                  {/* No: always call renderFieldContent which handles canEdit internally */}
                  {renderFieldContent(f)}
                </div>
              ))}

              {/* Stats (always) */}
              <div>...stats...</div>
            </div>
          </div>
        </div>
      </div>

      {/* Floating config panel (portal) */}
      {showConfig && createPortal(
        <div style={{ position:'fixed', inset:0, zIndex:9998 }} onClick={() => setShowConfig(false)}>
          <div
            onClick={e => e.stopPropagation()}
            style={{
              position: 'absolute',
              top: panelPos.top,
              left: panelPos.left,
              width: panelPos.width,
              zIndex: 9999,
              background: 'rgba(0,0,0,0.9)',
              border: '1px solid rgba(255,255,255,0.3)',
              borderRadius: '10px',
              padding: '16px',
              maxHeight: '400px',
              overflowY: 'auto',
              backdropFilter: 'blur(10px)',
              boxShadow: '0 8px 32px rgba(0,0,0,0.6)',
              fontFamily: 'var(--font-mono)',
              fontSize: '13px',
              color: '#fff',
            }}
          >
            <div style={{ display:'flex', justifyContent:'space-between', alignItems:'center', marginBottom:'10px' }}>
              <span style={{ fontWeight:'bold', fontSize:'14px' }}>Configure Sections</span>
              <button onClick={() => setShowConfig(false)} style={{ background:'none', border:'none', color:'#fff', fontSize:'18px', cursor:'pointer' }}>×</button>
            </div>

            {activeFields.filter(f => !f.field_key.startsWith('custom_')).map(f => (
              <label key={f.field_key} style={{ display:'flex', alignItems:'center', gap:'8px', marginBottom:'6px', cursor:'pointer' }}>
                <input
                  type="checkbox"
                  checked={f.visible}
                  onChange={() => toggleField(f.field_key)}
                />
                {FIELD_LABELS[f.field_key] || f.field_key}
              </label>
            ))}

            {activeFields.some(f => f.field_key.startsWith('custom_')) && (
              <>
                <div style={{ fontSize:'11px', textTransform:'uppercase', margin:'10px 0 6px', color:'rgba(255,255,255,0.5)' }}>Custom</div>
                {activeFields.filter(f => f.field_key.startsWith('custom_')).map(f => (
                  <div key={f.field_key} style={{ display:'flex', alignItems:'center', gap:'8px', marginBottom:'6px' }}>
                    <label style={{ display:'flex', alignItems:'center', gap:'6px', flex:1, cursor:'pointer' }}>
                      <input type="checkbox" checked={f.visible} onChange={() => toggleField(f.field_key)} />
                      <span>{f.label || 'Untitled'}</span>
                    </label>
                    <button onClick={() => removeCustom(f.field_key)} style={{ ... }}>Remove</button>
                  </div>
                ))}
              </>
            )}

            <button onClick={addCustom} style={{ marginTop:'10px' }}>+ Add Custom Section</button>
          </div>
        </div>,
        document.body
      )}
    </div>
  );
}
```

### File: `src/components/profile/ProfileGrid.tsx`

Ensure the 📝 button captures the button rect:

```tsx
<button
  className="widget-control-btn widget-control-config"
  onClick={(e) => {
    const rect = e.currentTarget.getBoundingClientRect();
    window.dispatchEvent(new CustomEvent('profile:toggle-config', {
      detail: { widgetId: widget.id, btnRect: rect }
    }));
  }}
  title="Configure sections"
>
  📝
</button>
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/components/profile/widgets/WidgetProfileHeader.tsx` | Complete rewrite using `custom_profile_fields` as single source of truth |
| `src/components/profile/ProfileGrid.tsx` | Verify 📝 button passes `btnRect` |

## Verification

- `npm run build`: zero errors
- View mode: only visible sections shown (bio + birthday + interests + stats by default)
- Edit mode: same visible sections, editable inline (bio textarea, custom fields title+content)
- Click 📝 → panel drops down directly below the button
- Check/uncheck fields in panel → widget content updates immediately
- Save profile → visibility persists after reload

## Boundaries

- No backend changes
- No new dependencies
- `custom_profile_fields` JSONB schema from Sprint 24 is the single source of truth
