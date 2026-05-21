## 📚 References

- [OWASP Secure Coding Practices](https://owasp.org/www-project-secure-coding-practices-quick-reference-guide/)
- [Tauri Security Guidelines](https://v2.tauri.app/concept/security/)
- [AES-GCM Specification](https://csrc.nist.gov/publications/detail/sp/800-38d/final)
- [Argon2 Specification](https://datatracker.ietf.org/doc/html/rfc9106)

---

# SYSTEMS ANALYSIS & STRATEGIC ROADMAP

*Prepared by the Systems Agent — 2026-03-15*
*Based on full codebase audit: ~22,925 lines Rust (46 files), ~12,000 lines TypeScript/React, 6,478 lines CSS, 110+ Tauri commands, 13 redb tables, 8 Source connectors, 13 screen types.*

> **Reading guide:** This analysis is structured as a gap-map between the **spec** (what TECHNICAL_SPEC.md and ROADMAP.md describe) and the **implementation** (what actually compiles and runs today). Each section grades the health of a subsystem on a 4-point scale: 🟢 Solid, 🟡 Functional with caveats, 🟠 Partially implemented, 🔴 Not yet started.

---
