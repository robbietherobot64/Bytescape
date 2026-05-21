## Email sources
- Linked IMAP accounts (Gmail, Outlook, ProtonMail Bridge, Fastmail, custom)
  - Headers synced incrementally (UIDVALIDITY + HIGHESTMODSEQ)
  - Bodies fetched lazily on demand
  - IDLE push notifications when app is focused
- ActivityPub direct messages (routed to email lens, Mode B)
