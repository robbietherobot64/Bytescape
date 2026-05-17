## 8. Email Engine

Bytescape integrates email as a first-class communication channel, extending the multi-protocol vault to unify social posts, DMs, and email in one local-first interface.

### 8.1 Operating Modes

| Mode | Description | Server Dependency |
|------|-------------|-------------------|
| **A: Linked Email** | IMAP/SMTP client for existing accounts (Gmail, Outlook, etc.) | None |
| **B: AP Messaging** | Private AP messages via `@user@bytescape.social` addressing | AP host required |
| **C: Hosted Email** | Full `user@bytescape.social` email with MX infrastructure | MX server required |

Mode A ships first. Modes B and C build incrementally on Phase 4/5 infrastructure.

### 8.2 Architecture

```
┌──────────── FRONTEND (Lens) ─────────────┐   ┌──────────── BACKEND (Engine) ─────────────┐
│                                           │   │                                            │
│  EmailScreen.tsx (3-panel layout)         │   │  connectors/email.rs                       │
│    ├─ FolderSidebar                       │   │    ├─ ImapClient (async-imap)               │
│    ├─ ThreadList                          │   │    │   ├─ connect / authenticate             │
│    └─ MessageView (sandboxed HTML)        │   │    │   ├─ list_folders / fetch_headers       │
│                                           │   │    │   ├─ fetch_body (lazy, on demand)       │
│  EmailComposer.tsx (Tiptap-based)         │   │    │   ├─ IDLE (push) / poll (fallback)      │
│    ├─ To/CC/BCC with contact autocomplete │   │    │   └─ search (server-side IMAP SEARCH)   │
│    ├─ Subject + rich text body            │   │    │                                         │
│    └─ Attachment picker                   │   │    ├─ SmtpSender (lettre)                   │
│                                           │   │    │   ├─ send / reply / forward             │
│  hooks/useEmail.ts                        │   │    │   └─ multipart (HTML + plaintext)       │
│  store/emailStore.ts (Zustand)            │   │    │                                         │
│                                           │   │    ├─ EmailParser (mail-parser)              │
│                                           │   │    │   ├─ RFC 5322 / MIME parsing            │
│                                           │   │    │   ├─ JWZ thread reconstruction          │
│                                           │   │    │   └─ attachment extraction → Iroh blobs │
│                                           │   │    │                                         │
│                                           │   │    └─ VaultBridge                            │
│                                           │   │        └─ email → BytescapeItem (Article)    │
│                                           │   │                                              │
│                                           │   │  db/email.rs                                 │
│                                           │   │    ├─ EMAIL_HEADERS_TABLE (redb)             │
│                                           │   │    ├─ EMAIL_BODIES_TABLE (redb, lazy)        │
│                                           │   │    └─ EMAIL_ACCOUNTS_TABLE (redb)            │
│                                           │   │                                              │
└───────────────────────────────────────────┘   └──────────────────────────────────────────────┘
          │ Tauri IPC (invoke / events)                         │
          └─────────────────────────────────────────────────────┘
```

### 8.3 Data Model

**EmailAccount** — linked email account configuration:
- `id` (UUID), `owner_did`, `display_name`, `email_address`
- `imap_host`, `imap_port`, `smtp_host`, `smtp_port`
- `auth_method`: `Password` | `OAuth2` | `AppPassword`
- Credentials stored encrypted in keychain (NOT in the account record)
- `last_sync`, `active`

**EmailHeader** — envelope metadata (stored in redb for fast listing):
- `uid` (IMAP UID), `account_id`, `message_id` (RFC 2822)
- `in_reply_to`, `references[]` — for JWZ threading
- `from`, `to[]`, `cc[]`, `subject`, `date`, `folder`, `flags[]`
- `has_attachments`, `snippet` (first ~200 chars), `thread_id` (computed)

**EmailBody** — full message content (fetched lazily from IMAP on demand):
- `uid`, `account_id`, `text_plain`, `text_html`
- `attachments[]`: `{ filename, mime_type, size, blob_hash?, inline }`

### 8.4 Integration Points

The email engine reuses existing infrastructure extensively:

| System | Reuse |
|--------|-------|
| Identity (`LinkedAccount`) | Add `protocol: "email"` with IMAP/SMTP credentials |
| Message vault (`VaultMessage`) | Emails stored with `source: "email"` |
| Connector pattern (`Source` enum) | Add `Email` variant |
| Navigation (`Screen`/`SidebarItem`) | Add `"email"` as singleton module tab |
| Vault archival (`BytescapeItem`) | Emails archived as `Article` type |
| Blob storage (Iroh) | Attachments stored content-addressed |
| Contact graph | Email addresses merged with social contacts |
| Keychain (ChaCha20-Poly1305) | IMAP/SMTP credentials encrypted at rest |
| HTML sanitizer (DOMPurify) | Reused for email HTML rendering |
| Rich text editor (Tiptap) | Reused for email composition |
| OAuth2 flows | Reused for Gmail/Outlook authentication |

### 8.5 Security Considerations

- **HTML rendering**: Email HTML is adversarial. Rendered in sandboxed `<iframe srcdoc>` with DOMPurify sanitization. No `<script>`, `<iframe>` (nested), `onclick`, or remote resource loading by default.
- **Tracking pixel blocking**: Remote images blocked by default. User explicitly opts in per-message.
- **Credential storage**: IMAP/SMTP passwords and OAuth2 tokens stored in the existing encrypted keychain (ChaCha20-Poly1305 + Argon2id KDF). Never stored in plaintext.
- **OAuth2 token refresh**: Gmail/Outlook tokens require periodic refresh. Handled by the same token lifecycle management used for Bluesky and Mastodon OAuth.
- **Rate limiting**: Gmail IMAP has aggressive rate limits for OAuth2 apps. Exponential backoff on `THROTTLED` responses. Configurable sync intervals.

### 8.6 Crate Dependencies

| Crate | Purpose | Downloads | Status |
|-------|---------|-----------|--------|
| `async-imap` v0.11 | Async IMAP client (tokio-native) | 344K | Stable |
| `lettre` v0.11 | SMTP email sending | 7.7M | Very mature |
| `mail-parser` v0.11 | RFC 5322 / MIME parsing | 1.3M | Stalwart Labs |
| `mail-builder` | RFC 5322 message construction | ~500K | Stalwart Labs |

All crates use tokio async runtime (already in dependency tree). TLS via `tokio-rustls` (transitive through `reqwest`).

---

# SYSTEM DESIGN & DATA FLOWS


This document defines the end-to-end data flow and storage architecture for:

1. Bluesky/Facebook post cloning and timeline display
2. Media extraction and Vault storage/display
3. Messaging import + real-time chat + archived chat partitions
4. Hard deletion pathways (Clear Vault + account switch)
5. Email reading, composing, and vault archival
