# Bytescape Technical Specification

**Last major revision:** 2026-03-25 — Server architecture (Phase 4.5) integrated. See §1.3, §4.2, §5, §7.

This document aggregates the core technical specifications for Bytescape: Architecture, System Design, Storage Boundaries, and Security.



---

# ARCHITECTURE


Bytescape is a local-first, peer-to-peer (P2P) social data vault and unified communication client.

**Core Philosophy:** "Low Floor, High Ceiling."
- **Low Floor:** Zero-configuration, cloud-like convenience for average users.
- **High Ceiling:** Fully independent, self-hosted and/or off-grid p2p capabilities for power users.

## Contents

- [1. System Architecture: Engine & Lens](./1_system_architecture_engine_lens.md)
- [2. Data Architecture: The Willow Vault](./2_data_architecture_the_willow_vault.md)
- [3. Syndication & Audience Control](./3_syndication_audience_control.md)
- [3.4 Profile Generation (The Builder)](./3_4_profile_generation_the_builder.md)
- [3.5 Peer Profile Browser](./3_5_peer_profile_browser.md)
- [4. Networking: "The People's Cloud"](./4_networking_the_people_s_cloud.md)
- [5. Identity & Access](./5_identity_access.md)
- [6. User Experience: The Library Model](./6_user_experience_the_library_model.md)
- [7. Federation & Interoperability](./7_federation_interoperability.md)
- [8. Email Engine](./8_email_engine.md)
- [1) Data Sources](./1_data_sources.md)
- [Social post sources](./social_post_sources.md)
- [Messaging sources](./messaging_sources.md)
- [Email sources](./email_sources.md)
- [Media sources](./media_sources.md)
- [2) Display Interfaces](./2_display_interfaces.md)
- [Feed screen tabs](./feed_screen_tabs.md)
- [Vault screen](./vault_screen.md)
- [Chat screen](./chat_screen.md)
- [Email screen](./email_screen.md)
- [3) Storage Configuration](./3_storage_configuration.md)
- [Local index store (redb)](./local_index_store_redb.md)
- [Sync/media store (Iroh)](./sync_media_store_iroh.md)
- [Email store (redb)](./email_store_redb.md)
- [Ownership and isolation](./ownership_and_isolation.md)
- [4) End-to-End Flow](./4_end_to_end_flow.md)
- [A. Post cloning + feed rendering](./a_post_cloning_feed_rendering.md)
- [B. Media extraction to Vault](./b_media_extraction_to_vault.md)
- [C. Messages and chat partitioning](./c_messages_and_chat_partitioning.md)
- [E. Email reading, composing, and archival](./e_email_reading_composing_and_archival.md)
- [D. Deletion pathways](./d_deletion_pathways.md)
- [5) Required Functions / Contracts](./5_required_functions_contracts.md)
- [Import and feed contracts](./import_and_feed_contracts.md)
- [Vault/media contracts](./vault_media_contracts.md)
- [Email contracts](./email_contracts.md)
- [Chat contracts](./chat_contracts.md)
- [Deletion/auth contracts](./deletion_auth_contracts.md)
- [6) Current Guarantees](./6_current_guarantees.md)
- [Overview](./overview.md)
- [Storage Decision Matrix](./storage_decision_matrix.md)
- [Data Flow Diagrams](./data_flow_diagrams.md)
- [Table Schemas](./table_schemas.md)
- [Ownership Rules](./ownership_rules.md)
- [Migration Strategy](./migration_strategy.md)
- [Performance Considerations](./performance_considerations.md)
- [Error Handling](./error_handling.md)
- [Future Considerations](./future_considerations.md)
- [Scope](./scope.md)
- [Current State](./current_state.md)
- [Evaluation Summary](./evaluation_summary.md)
- [Decision](./decision.md)
- [Proposed Execution Plan](./proposed_execution_plan.md)
- [Acceptance Criteria for Full Swap](./acceptance_criteria_for_full_swap.md)
- [Notes on Dependencies](./notes_on_dependencies.md)
- [🔐 Encryption](./encryption.md)
- [🛡️ Content Security Policy (CSP)](./content_security_policy_csp.md)
- [🔑 Token Management](./token_management.md)
- [📁 File System Security](./file_system_security.md)
- [🔒 P2P Security](./p2p_security.md)
- [🚨 Security Incident Response](./security_incident_response.md)
- [🔍 Security Audit Checklist](./security_audit_checklist.md)
- [📚 References](./references.md)
- [1. System Topology — Actual vs. Planned](./1_system_topology_actual_vs_planned.md)
- [2. Subsystem Health Assessment](./2_subsystem_health_assessment.md)
- [3. Architectural Strengths](./3_architectural_strengths.md)
- [4. Weaknesses, Technical Debt & Risk Vectors](./4_weaknesses_technical_debt_risk_vectors.md)
- [5. Data Flow Analysis — Critical Paths](./5_data_flow_analysis_critical_paths.md)
- [6. Strategic Opportunities — Ranked by Impact × Feasibility](./6_strategic_opportunities_ranked_by_impact_feasibility.md)
- [7. Dependency Risk Assessment](./7_dependency_risk_assessment.md)
- [8. Cross-Cutting Concerns](./8_cross_cutting_concerns.md)
- [9. Maturity Model — Where Bytescape Sits Today](./9_maturity_model_where_bytescape_sits_today.md)
- [10. Systems Interaction Diagram — Current Implementation](./10_systems_interaction_diagram_current_implementation.md)
- [11. Recommended Execution Priorities](./11_recommended_execution_priorities.md)
