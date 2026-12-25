---
name: aum-preserve-architecture
description: Resolve AuMaatiKaaya ownership, dependency or authority questions when introducing a capability, refactoring across boundaries, considering an architecture decision, or updating engineering guidance after a material change.
---

# Preserve AuMaatiKaaya architecture

Use the [root authority order](../../../../AGENTS.md#architecture-authority-and-conflict-resolution), [AuMaatiKaaya's agent guide](../../../AGENTS.md), and the accepted [ADR-008](../../../../bijmantraOrg/.ai/decisions/ADR-008-aumaatikaaya-production-track-and-vegas-principle.md). Follow the newest applicable accepted decision on the specific question. Check each decision's status, scope, supersession, and conditions before relying on it. Preserve the operator's authority over changes to architecture, ownership, security guarantees, specifications, and public compatibility.

## Find the owner before changing the boundary

- Trace the behavior from its entry point and callers to the authoritative write path. Inspect the owning capability's public interface, Cargo dependencies or frontend imports, schema ownership, and tests. A catalog entry or module name is a lead. Use the [local catalog](../../../../Ambika/ideal-module-catalog/README.md) for canonical identity and classification and code for implementation evidence.
- Before changing lot links, clients or quantities, check purpose and provenance against [ADR-010](../../../../bijmantraOrg/.ai/decisions/ADR-010-research-seed-lots-in-seed-bank.md) and the [lot glossary](../../../docs/SEED-LOT-TERMINOLOGY-AND-OWNERSHIP-PLAN.md#use-these-words-consistently). Seed Bank owns research custody. Germplasm retains identity, Seed Bank retains the stock ledger and Seed Operations handles separate commercial workflows. Preserve grants, IDs and receipts. Never infer a handoff from a label or missing accession.
- Keep capability rules and artifacts with the capability. Let `aum-wiring` and frontend `app/` compose them. Use public interfaces across capabilities, leaving reusable infrastructure domain-neutral and preserving shared PostgreSQL's logical data ownership. Make a new crate, shared abstraction, or deployment unit only when the requirement justifies it.
- For a refactor, identify the behavior and entry points callers rely on, including BrAPI and REST aliases, IDs and field semantics, route links, permissions, and persistence. Preserve them during incremental moves unless an accepted change specifies migration and compatibility. Review actual dependency edges and compare the relevant contract or integration tests before and after.

## Keep decisions, procedures, and evidence in their owning records

| Knowledge | Home and update rule |
| --- | --- |
| Engineering instructions | Update the affected `AGENTS.md` or skill only when the reusable way of working changes. Link the rule to its authority and keep the key decision in one place. |
| Architecture and decision history | Use the existing [decision directory](../../../../bijmantraOrg/.ai/decisions) for material choices. Record status, scope, alternatives, rationale, consequences, compatibility or migration, and what it supersedes. When superseding a decision, retain its rationale and add a link to the successor. |
| Operational procedures | Maintain the relevant [runbook](../../../docs/operations-runbook.md) and link the commands to the configuration they exercise. Protect secrets and preserve the recovery procedure. |
| Implemented behavior and lessons | Put verification next to the owning tests or in the [implementation ledger](../../../docs/raw/IMPLEMENTATION-LEDGER.md) when preserving pilot or program evidence. Record symptom, cause, scope, and check that would catch recurrence. Distinguish observed behavior, preference, proposal, and historical result. |

If a skill conflicts with a newer accepted decision, follow the decision, identify the stale passage, and correct the guidance within scope. If code conflicts with a decision, document the mismatch and pursue an authorized repair or decision. Use `git log` or `git blame` when a removed behavior or seemingly redundant seam lacks a clear rationale.

For example, ADR-008 selects AuMaatiKaaya and supersedes the reference-only recommendation in the older [development plan](../../../DEVELOPMENT-PLAN.md). Its defect inventory remains useful as dated evidence. [ADR-009](../../../../bijmantraOrg/.ai/decisions/ADR-009-reevu-data-ownership-and-staged-database-strategy.md) governs Reevu data ownership and staging. Confirm implemented stages in code and runtime evidence before relying on an integration.
