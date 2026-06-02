# Sprint 35b — Data Import Redesign (Frontend)

**Target:** `frontend-executor` | **Directory:** `bytescape-frontend/`

## Background

The AccountsScreen Google Takeout ZIP upload card needs replacement with Google OAuth-powered import. The backend (Sprint 35a) adds `GET /api/google/authorize`, `GET /api/google/callback`, and `GET /api/google/imports`. The frontend needs a "Connect Google" button that opens the authorize flow and displays import progress.

## Required Changes

### 1. Replace Google Takeout with Google OAuth Import

**File:** `screens/AccountsScreen.tsx`

Find and replace the Google Takeout ZIP upload section (around line 390 area where RSS and import cards live) with:

1. **"Google Import" card** with a "Connect Google" button
2. Opens `GET /api/google/authorize` in a popup window (passing auth token via URL param or the backend reads it from state)
3. **Import status display** that polls `GET /api/google/imports` to show photo/calendar/YT import progress
4. Keep the RSS subscription card as-is

```typescript
// State additions
const [googleImporting, setGoogleImporting] = useState(false);
const [googleImports, setGoogleImports] = useState<any[]>([]);

// Load existing imports on mount
useEffect(() => {
  const loadImports = async () => {
    try {
      const data = await api<any[]>('/api/google/imports');
      setGoogleImports(data || []);
    } catch {}
  };
  loadImports();
}, []);

// Handle Google import button click
const handleGoogleImport = () => {
  const token = localStorage.getItem('bytescape_token');
  if (!token) { setFormError('Not logged in'); return; }
  setGoogleImporting(true);
  // The backend authorize endpoint reads the JWT from headers
  // Use a fetch with the auth token in headers
  fetch('http://localhost:8080/api/google/authorize', {
    headers: { Authorization: `Bearer ${token}` }
  }).then(res => res.json()).then(data => {
    if (data.auth_url) {
      window.open(data.auth_url, 'google-import', 'width=600,height=700');
    }
  }).catch(e => {
    setFormError(e.message || 'Failed to start Google import');
    setGoogleImporting(false);
  });
};

// UI: Replace the Google Takeout card with:
<div className="account-card">
  <div className="account-card-header">
    <div style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--text-primary)' }}>Google Import</div>
    <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Import photos, calendar & YouTube subs via Google OAuth</div>
  </div>
  <div className="account-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
    <button
      className="btn"
      onClick={handleGoogleImport}
      disabled={googleImporting}
      style={{ alignSelf: 'flex-start' }}
    >
      {googleImporting ? 'CONNECTING...' : 'CONNECT GOOGLE'}
    </button>
    
    {googleImports.length > 0 && (
      <div style={{ marginTop: 8 }}>
        <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 4 }}>Import History:</div>
        {googleImports.map((imp: any) => (
          <div key={imp.id} style={{ fontSize: 12, padding: '4px 0', borderTop: '1px solid var(--border-color)' }}>
            <span style={{ color: 'var(--text-primary)' }}>
              {new Date(imp.created_at).toLocaleDateString()} — {imp.status}
            </span>
            {imp.metadata && (
              <span style={{ color: 'var(--text-muted)', marginLeft: 8 }}>
                Photos: {imp.metadata.photos || 'pending'}
                {' | '}Calendar: {imp.metadata.calendar || 'pending'}
                {' | '}YouTube: {imp.metadata.youtube || 'pending'}
              </span>
            )}
          </div>
        ))}
      </div>
    )}
  </div>
</div>
```

### 2. Make authorize endpoint return JSON with auth_url

**Note:** The backend `GET /api/google/authorize` written in Sprint 35a currently uses `axum::response::Redirect`. The frontend needs it as a JSON response to open in a popup. The backend executor should change it to:

```rust
// Return JSON with auth_url instead of Redirect
Ok(Json(serde_json::json!({"auth_url": auth_url})))
```

If the backend already returns Redirect, the frontend can alternatively use `window.location.href` instead of a popup. But popup is preferred for UX.

## Files to Modify

| File | Change |
|------|--------|
| `screens/AccountsScreen.tsx` | Replace Google Takeout ZIP upload card with Google OAuth import card + import status display |

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run build
```

## Boundaries

- Do NOT touch backend code
- Do NOT modify LoginFlow.tsx (Google login is separate)
- Do NOT change RSS subscription UI
- Keep the existing AccountScreen structure (only replace the import section)

## Post-Sprint Handoff

Update kanban card BS-60 (Google OAuth import) to Done.
