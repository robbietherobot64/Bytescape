# Sprint 44b — Profile Fix Pack: Frontend

**Target:** `frontend-executor` | **Directory:** `bytescape-frontend/`

## Background

User feedback from Sprint 43 identified:
1. **Profile Posts tab shows "No posts yet" on initial load** — the `WidgetNavigation` `loadPosts` catch block silently swallows errors. Likely a transient fetch failure or timeout.
2. **Profile header fields are not editable during edit mode** — location, website, pronouns, birthday, occupation, relationship_status render as static chips even when `editing=true`, so there's no way to change them.
3. **User-requested note:** Mobile responsiveness should be app-wide, not just profiles. This is acknowledged but kept out of scope for this fix sprint.

## Required Changes

### 1. WidgetNavigation error handling + resilience

**File:** `src/components/profile/widgets/WidgetNavigation.tsx`

The `loadPosts` catch block silently fails:
```typescript
const loadPosts = useCallback(async (reset = false) => {
    const off = reset ? 0 : feedOffset;
    setFeedLoading(true);
    try {
      const data = await profileApi.feed(profile.username, 20, off, postFilter);
      // ...
    } catch {
      setFeedHasMore(false); // ← swallows error, no user feedback
    } finally {
      setFeedLoading(false);
    }
}, [profile.username, feedOffset, postFilter.source, postFilter.dateFrom, postFilter.dateTo]);
```

Add error state and display:
```typescript
const [feedError, setFeedError] = useState<string | null>(null);
```

In `loadPosts`, replace the bare `catch`:
```typescript
catch (err: any) {
    setFeedHasMore(false);
    setFeedError(err.message || 'Failed to load posts');
} finally {
    setFeedLoading(false);
}
```

When `loadPosts(true)` is called (on first mount or filter change), clear error:
```typescript
setFeedError(null);
```

In the Posts tab render area (line ~148), pass `feedError` through to `ProfilePosts` or display directly above it:
```typescript
{activeTab === 'posts' && feedError && (
  <div style={{ padding: '12px', color: 'var(--danger)', fontSize: '13px', borderBottom: '1px solid var(--border-color)' }}>
    {feedError} <button className="btn" style={{ marginLeft: '8px', fontSize: '12px' }} onClick={() => { setFeedError(null); loadPosts(true); }}>Retry</button>
  </div>
)}
{activeTab === 'posts' && (
  <ProfilePosts posts={feedPosts} hasMore={feedHasMore} loading={feedLoading} onLoadMore={() => loadPosts(false)} error={feedError} />
)}
```

Actually `ProfilePosts` doesn't accept `error` prop. Simpler: render the error above `ProfilePosts` directly in WidgetNavigation, and don't pass it down.

### 2. Make standard profile fields editable in WidgetProfileHeader

**File:** `src/components/profile/widgets/WidgetProfileHeader.tsx:202-327` (renderFieldContent)

Standard built-in fields (`location`, `website`, `pronouns`, `birthday`, `age`, `occupation`, `relationship_status`, `interests`) currently render as static chips in both edit and view modes. When `editing=true`, they need to render as editable inputs.

The existing logic in `renderFieldContent`:
```typescript
// Standard built-in fields — rendered as chips
const content = getFieldContent(fkey);
if (!content) return null;
// ... chip rendering
```

Refactor so that when `canEdit` is true, each field shows an input:

```typescript
// Standard built-in fields
const content = getFieldContent(fkey);

if (canEdit) {
    return (
      <input
        className="profile-edit-input"
        value={content || ''}
        onChange={e => onEditFormChange?.(
          { ...editForm, [fkey]: e.target.value || null } // <-- PROBLEM: editForm is Record<string, unknown>
        )}
        placeholder={FIELD_LABELS[fkey] || fkey}
        style={{ color:'#fff', background:'rgba(0,0,0,0.4)' }}
      />
    );
}
if (!content) return null;
// ... chip rendering
```

Wait, `getFieldContent` for birthday returns the formatted string `fmtBirthday(...)`. For editing, we need the raw value (from `editForm.birthday || profile.birthday`). The existing `getFieldContent` computes the formatted version. We need a separate raw-access function or modify the logic.

For birthday, the input should be `type="date"` with the raw birthday string, not the formatted display string.

For interests, it should be the tag input (type + Enter) instead of a chip.

For stats, it stays as static display always.

For bio, it already shows a textarea in edit mode.

So the fix is specific per field. Here's the plan per field in `renderFieldContent`:

- `location` → edit: `<input value={raw} onChange=>`; view: chip
- `website` → edit: `<input value={raw} onChange=>`; view: link chip
- `pronouns` → edit: `<input value={raw} onChange=>`; view: chip
- `birthday` → edit: `<input type="date" value={raw} onChange=>`; view: chip
- `age` → always static (computed from birthday, no separate input needed); view: chip
- `occupation` → edit: `<input value={raw} onChange=>`; view: chip
- `relationship_status` → edit: `<select value={raw} onChange=>`; view: chip
- `interests` → edit: tag input (reuse from ProfileEditForm / ProfileDetails); view: chip

The `renderFieldContent` function already receives `canEdit` (editing && isOwn). We just need to add edit-mode branches for each of these fields.

For `birthday` specifically, the `editForm` birthday is sent to backend already by ProfileScreen. We just need the input to work on the frontend.

Let's see the existing code for these fields in `WidgetProfileHeader`:

```typescript
function getFieldContent(fkey: string): string | null {
    switch (fkey) {
      case 'location':
        return (editing && editForm ? (editForm.location as string) : profile.location) || null;
      case 'birthday': {
        const bd = editing && editForm ? (editForm.birthday as string) : profile.birthday;
        return bd ? fmtBirthday(bd) : null;
      }
      case 'age': {
        const bd = editing && editForm ? (editForm.birthday as string) : profile.birthday;
        const a = ageFromBirthday(bd);
        return a !== null ? `${a} years old` : null;
      }
      case 'occupation':
        return editing && editForm ? ((editForm.occupation as string) || null) : (profile.occupation || null);
      case 'relationship_status':
        return editing && editForm ? ((editForm.relationship_status as string) || null) : (profile.relationship_status || null);
      case 'pronouns':
        return editing && editForm ? ((editForm.pronouns as string) || null) : (profile.pronouns || null);
      case 'website':
        return editing && editForm ? ((editForm.website as string) || null) : (profile.website || null);
      case 'interests': {
        const interests = editing && editForm ? (editForm.interests as string[]) : profile.interests;
        return interests && interests.length > 0 ? interests.join(', ') : null;
      }
      default:
        return null;
    }
}
```

The problem is `getFieldContent` returns the formatted string (e.g., `fmtBirthday` for birthday, `join(', ')` for interests). For editing, we need to show the raw `editForm[field] || profile[field]` value, not the formatted display.

So we need a new function `getFieldRawValue(fkey)` that returns the raw editable value, and use it in the edit-mode input fields.

Or we can add edit-mode branches inside `renderFieldContent` for each field BEFORE falling through to the chip display.

Let's structure it like this in `renderFieldContent`:

```typescript
if (fkey === 'location') {
    const raw = editing && editForm ? (editForm.location as string || '') : (profile.location || '');
    if (canEdit) return <input ... value={raw} onChange={e => onEditFormChange?.({ ...editForm, location: e.target.value || null })} />;
    const content = raw;
    if (!content) return null;
    return <span className="profile-chip" style={chipStyle}>{emoji.location} {content}</span>;
}
```

Wait, but `renderFieldContent` is inside a loop over `sortedVisible`. The existing code has a switch-style if/else. We should refactor the standard fields to be handled individually.

Also, `Relationship_status` is a select dropdown, so it needs a `<select>` element.

`interests` needs a tag input. We should reuse the tag input logic from `ProfileDetails` or `ProfileEditForm`.

Actually, if we look at the existing architecture: the `ProfileScreen` edit form already has `location`, `website`, etc. When you click Edit in `ProfileToolbar`, the `handleEdit()` function sets those fields in `editForm`. Then `WidgetProfileHeader` receives `editForm` and `onEditFormChange`. The WidgetProfileHeader `renderFieldContent` needs to use those props to actually edit the fields.

So the frontend fix is to modify `renderFieldContent` in `WidgetProfileHeader` to show editable inputs for standard fields when `canEdit = true`.

This involves touching only `WidgetProfileHeader.tsx`.

### 3. (Out of scope for this sprint)
App-wide mobile responsive layout — user noted as future work.

## Files to Modify

| File | Change |
|------|--------|
| `src/components/profile/widgets/WidgetNavigation.tsx` | Add `feedError` state, display error + retry button above PostCard list |
| `src/components/profile/widgets/WidgetProfileHeader.tsx:288-327` | Add edit-mode input branches for location, website, pronouns, birthday, occupation, relationship_status, interests before chip rendering |

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run build
```

### Manual verification:
1. Open profile → Posts tab → if external API fetch fails, error message + Retry button appears (test by temporarily blocking domain in browser devtools)
2. Click Edit → verify location, website, pronouns, birthday, occupation, relationship_status show editable inputs instead of static chips
3. Birthdate input: type="date" works and saves correctly
4. Interests: type in tag input, press Enter to add, × to remove
5. Relationship_status: dropdown select works
6. Click Save → changes persist after refresh
7. Verify on mobile: edit button hidden (already working from Sprint 43)

## Boundaries
- Do NOT modify backend code (handled in Sprint 44a)
- Do NOT touch desktop grid editing behavior
- Do NOT modify widget types, theme system, or ProfileToolbar
- Do NOT implement app-wide mobile responsive layout (future sprint)

## Post-Sprint Handoff
Update ROADMAP.md Known Issues: add "Mobile responsive layout needed app-wide (not just profiles)"
