## 3.4 Profile Generation (The Builder)

Every Bytescape user owns a **sovereign static profile** — a customizable mini-website served from their Willow store.

- **Visual Builder (GrapesJS):** A drag-and-drop module builder generates clean HTML/CSS for non-technical users. Widgets include away message, music player, friends list, and guestbook.
- **Raw Override:** Advanced users upload custom HTML/CSS/JS directly to their local Willow directory. Custom code runs in a sandboxed `<iframe>` to prevent XSS.
- **Dual-Format Serving:** The profile URL serves HTML to human visitors and structured data (Atom feed / AT Protocol Lexicons) simultaneously to feed aggregators. Backend consumers autodiscover the machine-readable endpoint via `<link rel="alternate">` in the HTML `<head>`.
- **DID Discovery via `<meta>` tags:** The profile embeds `<meta name="bytescape:did" content="did:plc:...">` so that the Bytescape client can resolve the owner's identity and populate cross-platform subscription links (ActivityPub, AT Protocol, RSS).
- **Aesthetic:** Profiles are visually inspired by MySpace/iGoogle — warmth, personality, tactile Aero-Skeuomorphic design language.
