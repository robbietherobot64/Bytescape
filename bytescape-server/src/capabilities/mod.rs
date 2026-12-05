//! Phase D capability-parity suites — outbound/federation seams.
//!
//! `#[path = "..."]` mounts mirror `src/api/mod.rs`'s exemplar mount
//! (`#[path = "capabilities_react.tests.rs"] mod capabilities_react_tests;`)
//! so each suite's module path's LAST segment equals its manifest
//! `test_module` value — the `parity_report` match rule is
//! `fn name contains <key with - → _>` AND
//! `last path segment == test_module` (`capabilities.toml` expansion rule 3).
//!
//! Test-only: every item here is `#[cfg(test)]`.

#[cfg(test)]
pub(crate) mod harness;

#[cfg(test)]
#[path = "ap_outbound.tests.rs"]
pub(crate) mod capabilities_ap_outbound_tests;

#[cfg(test)]
#[path = "at_outbound.tests.rs"]
pub(crate) mod capabilities_at_outbound_tests;

#[cfg(test)]
#[path = "provider_contract.tests.rs"]
pub(crate) mod capabilities_provider_contract_tests;

#[cfg(test)]
#[path = "smoke.tests.rs"]
pub(crate) mod capabilities_smoke_tests;
