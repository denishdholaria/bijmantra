---
name: aum-deliver-slice
description: Plan, implement, debug, or close a bounded AuMaatiKaaya capability that crosses layers or changes an end-to-end user or integration workflow. Select evidence that the outcome works through its real entry point.
---

# Deliver an AuMaatiKaaya vertical slice

Start with one observable outcome, its owning capability, the intended actor, and a small set of acceptance criteria. Use [AuMaatiKaaya's agent guide](../../../AGENTS.md) for repository constraints and the existing [outcome-first workflow](../../../../bijmantraOrg/.ai/skills/outcome-first-development.md) for scoping an ambiguous task.

For registered modules and pages, use the [assurance workflow](../../../module-assurance/README.md) to retrieve scoped evidence before implementation and append new verification afterwards.

## Trace the current workflow

Follow the real entry point, including the authenticated identity, to the authoritative record or result and back to the caller. Check ownership and prior decisions with [aum-preserve-architecture](../aum-preserve-architecture/SKILL.md) when a change could affect either. Read the applicable implementation skills only.

| Surface | What to establish |
| --- | --- |
| Domain and ownership | Business invariant, owning capability, required links to other records, and the existing operations that already satisfy the use case. |
| Contract, Rust, and wiring | Request, response, errors, compatibility, and which store the deployed router uses. See [aum-rust-backend](../aum-rust-backend/SKILL.md). |
| Data and governance | Migrations, persisted truth, transactions, authorization, tenancy, revisions and audit, and effects of failures and retries. See [aum-postgres-security](../aum-postgres-security/SKILL.md). |
| Web interaction | Route, typed client and proxy, form, state and cache, loading and error behavior, confirmation, and results after reload. See [aum-react-frontend](../aum-react-frontend/SKILL.md). |
| Operations | Applicable configuration, migration and rollout order, diagnostics, verification target, and recovery for the change. See the [operations runbook](../../../docs/operations-runbook.md). |

For each relevant surface, identify what needs an edit, what is reused with evidence, and what is outside the slice and why. Record that in the working plan or handoff in proportion to the task. A backend-only contract can reuse or omit a browser surface when the outcome and consumers warrant it.

## Deliver and verify

1. Implement the smallest complete path that meets the criteria. Preserve existing identities, contracts, and tenant boundaries. If a real dependency is missing, expose that state and record its scope.
2. Select checks that could disprove the outcome. Run them through the normal entry point and configuration, including relevant denial, retry, or failure cases. A fix entirely in the API can warrant browser evidence when it affects a user workflow. Use the [verification guide and field example](references/verification.md) to choose evidence beyond compilation.
3. Close with changed paths, reused dependencies that mattered, actual check results and configuration, and any pending evidence or rollout dependency. Capture a durable decision, operational lesson, or dated result where it belongs under [aum-preserve-architecture](../aum-preserve-architecture/SKILL.md).
