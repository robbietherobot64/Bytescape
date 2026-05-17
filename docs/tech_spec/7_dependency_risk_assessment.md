## 7. Dependency Risk Assessment

### External Service Dependencies

| Dependency | Risk | Mitigation |
|-----------|------|------------|
| Bluesky API (`bsky.social`) | Rate limits, API changes, downtime | Local-first design means app works without it; cached content survives disconnection |
| Bluesky OAuth (`bsky.social/.well-known/`) | Discovery endpoint changes | `CloudflareDnsTxtResolver` custom DNS for `_atproto-did.` records; PDS URL resolved from JWT |
| Iroh relay servers | Relay downtime blocks NAT-traversal | Direct QUIC connection works without relay if both peers have public IPs; Pkarr DHT fallback |
| Cloudflare DoH (`1.1.1.1`) | DNS resolution for OAuth handle lookup | Fallback to system DNS should be added |

### Crate/Library Dependency Risks

| Dependency | Version | Risk | Notes |
|-----------|---------|------|-------|
| `iroh` | 0.35.0 | Pre-1.0 API churn | Pin version, track releases |
| `atrium-oauth` | 0.1 | Very early — API may change significantly | Currently works; monitor `atrium` releases |
| `yrs` | 0.21 | Stable but niche | Yjs compatibility verified; CRDT semantics well-tested |
| `redb` | 2.4 | Stable | Consider migration to SQLite for secondary indexes |
| `grapesjs` (npm) | 0.22 | Large bundle (~500KB), complex API | Lazy-loaded; consider lighter alternative if bundle grows |
| `react` | 19.1 | Bleeding edge (React 19) | Concurrent features not yet leveraged; potential for Suspense boundaries |

---
