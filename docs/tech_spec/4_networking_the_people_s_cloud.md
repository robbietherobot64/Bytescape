## 4. Networking: "The People's Cloud"

Bytescape replaces centralized servers with a location-aware P2P mesh, supplemented by an always-on relay at `bytescape.social`.

### 4.1 Topology
- **Sovereign Nodes (Users):** The primary source of truth. Data lives on your device.
- **`bytescape.social` Relay (Phase 4.5):** Unified server providing:
    - **Iroh Relay:** Encrypted blob store-and-forward for offline devices. Mobile clients flush pending writes on app suspend; relay buffers incoming blobs and sends push notifications (APNs/FCM) to wake suspended apps.
    - **PDS Hosting:** AT Protocol Personal Data Server for Bluesky federation.
    - **AP Instance:** ActivityPub server for Mastodon/fediverse federation.
    - **Sync Bridge:** Bidirectional translation between Iroh, PDS, and AP.
- **Community Stations (Phase 5):** Encrypted "dumb stores" and Iroh relays.
    - **Role:** Provide 24/7 presence and bandwidth.
    - **Privacy:** Stations store *encrypted* shards; they cannot read user data.
    - **Auto-Docking:** Geohash-based discovery of nearest high-uptime Station.

### 4.2 Server Deployment
The entire server ships as a single `docker-compose.yaml`:
- `caddy` — Reverse proxy, auto-TLS, wildcard `*.bytescape.social` subdomains
- `postgres` — Shared database (Tranquil PDS + AP server + bridge)
- `pds` — AT Protocol PDS (Tranquil PDS — Rust, Postgres)
- `ap-server` — ActivityPub instance (custom axum)
- `iroh-relay` — Encrypted Iroh blob relay + push notifications
- `sync-bridge` — Internal daemon: Iroh ↔ SQL ↔ PDS ↔ AP translation

**Hardware:** Self-hosted testing (1-20 users): any machine with 2GB RAM, 50GB SSD. Small community (20-500): 4GB RAM, 2 CPU, 100GB SSD. Commercial scale (500+): 8GB+ RAM, 4+ CPU, S3 for blob offload.

### 4.2 Stealth Mode
Users can toggle "Stealth Mode" to sever all Station connections, relying purely on direct device-to-device Iroh connections or pairing with a self-hosted `bytescape-station` binary.

### 4.3 Resilience
- **Neighborhood Erasure Coding:** Data is sharded across the home station and regional neighbors. If a node fails, data can be rebuilt from parity shards.
