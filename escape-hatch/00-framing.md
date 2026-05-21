# Escape Hatch — Framing

## The Core Identity

Bytescape is a **new federated social network** where your imported digital history is a first-class part of your living presence.

**The core value:**
> Import your digital life from anywhere → it gets parsed, archived beautifully → and connected to a living social ecosystem you can still interact with.
>
> It takes your dead data and makes it alive again.

**The name:** "Escape" — a universal adapter for people to move their digital life from any platform into a sovereign, customizable home on the web.

## Key Design Decisions (from conversation)

### 1. Hosted-first, local-first optional

- The primary onboarding path is a simple "sign up now" website. Minimal friction.
- Local-first / P2P self-hosting is an **optional power-user path** that can be layered on later.
- This reverses the Phase 1 priority from the current architecture (which is local-first with a planned server relay). The server is now primary, the desktop app is optional.

### 2. Dual public/private archive display

- **Private Vault:** A file-browser view (thumbnail grid + list view) of all media ever posted or imported. Each file links back to its original post. Full metadata (date, location, post context). Google Drive level of functionality.
- **Public Profile:** A customizable page that displays imported and native posts in a public feed, filterable by source and date. Optional media gallery section. Acts as a homepage / portfolio / band page / business page.

### 3. High customizability

- Profile pages must be highly customizable — this is how users express themselves and make Bytescape their home on the web.
- The "MySpace/Tumblr" spirit: users should be able to build band profiles, business pages, personal archives, etc.
- This is a **universal adapter** for people to move to (escape) from any platform.

### 4. Salavage pragmatically

- Keep whatever aligns with the vision.
- Drop anything that was over-engineered, circuitous, or wasn't working (feed instability, junk data, P2P that may not actually work).
- The existing codebase has solid pieces: AP reader, subscription model, source enum, encrypted keychain, redb schema, some connector code. We keep what serves the vision and cut the rest.

## Open Questions for the Next Pass

1. **Tech stack:** Web-first implies a server-side stack (Python/Django? Go? Rust? Node?). The desktop app becomes a secondary client. Which server language maximizes speed of development while maintaining performance?
2. **Data model:** What's the minimal schema for an import record? Source, date, content, media attachments, provenance signature — what else?
3. **Import pipeline priority:** Which source first? Facebook JSON export is the most feature-complete archive format — start there?
4. **Profile customization:** How much customization is MVP vs future? CSS templates? Widget system? Drag-and-drop builder?
5. **Federation:** Does the server federate via ActivityPub natively, or through a bridge?
