## 3.5 Peer Profile Browser

The Bytescape client acts as a **specialized browser** for traversing the P2P profile graph.

- **Browser Shell:** Manages identity resolution, Willow/Iroh sync, and the unified toolbar.
- **Sandbox `<iframe>`:** When visiting a peer's profile, the custom HTML/CSS/JS renders in an isolated frame to prevent malicious code affecting the host application.
- **`<meta>` Tag Extraction:** On each profile visit, the shell reads the embedded meta tags to surface the owner's DID, their followed hashtags, and available subscription endpoints.
- **Swarm Caching:** High-traffic profiles distribute load organically — visitors temporarily cache and re-serve the cryptographically signed profile data they view. Optional dedicated **Pub nodes** ensure 24/7 availability for users who want guaranteed uptime without self-hosting.
- **NAT Traversal:** Iroh handles direct QUIC connections with automatic NAT traversal and relay fallback.
