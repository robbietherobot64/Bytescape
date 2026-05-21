## E. Email reading, composing, and archival
1. User links an external email account (IMAP/SMTP credentials stored in encrypted keychain).
2. IMAP sync engine fetches headers incrementally → stored in `EMAIL_HEADERS_TABLE`.
3. Email screen renders thread list from cached headers (no body fetch yet).
4. User opens a thread → `email_fetch_body` fetches full MIME from IMAP → parsed via `mail-parser` → stored in `EMAIL_BODIES_TABLE`.
5. HTML body rendered in sandboxed iframe with DOMPurify sanitization. Remote images blocked by default.
6. Attachments listed but not downloaded until user clicks → saved to Iroh blob cache.
7. Compose/reply/forward → `lettre` sends via SMTP with proper `In-Reply-To` + `References` headers.
8. "Archive to Vault" action converts email → `BytescapeItem` (Article type) + attachments → Iroh blobs.
9. IMAP IDLE provides push notifications for new messages (emits `email-new-message` Tauri event).
10. Background sync polls every 60s when app is minimized (IMAP IDLE requires active TCP connection).
