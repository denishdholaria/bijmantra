# React Frontend Prototype

This React/TypeScript application is the active UI prototype and the retained frontend direction. It has never served production traffic. Existing FastAPI and Rust API bindings are prototype integrations, not destination backend authority.

## Commands

Use Bun only:

```bash
bun install
bun run dev
bun run typecheck
bun run lint
bun run test:run
bun run build
```

E2E setup and execution:

```bash
bun run e2e:install
bun run e2e
```

## Boundary rule

Keep network access behind typed clients and capability boundaries so backend contracts can evolve without page-level rewrites. Enforce tenant, role, permission, policy, and data scope in the backend and use navigation filtering to make authorized workflows easier to find.

[ADR-008](../../bijmantraOrg/.ai/decisions/ADR-008-aumati-kaya-production-track-and-vegas-principle.md) supersedes the earlier cell gateway direction for the active production track. Follow the [AuMaatiKaaya agent guide](../AGENTS.md) for current architecture and engineering skills.

Do not display repository inventory as completion or production-readiness evidence.

## Module readiness

Start the loopback development server with `AUM_MODULE_ASSURANCE=1` to add Developer’s Notes and the readiness dashboard. See the [registry workflow](../module-assurance/README.md) for evidence, review and verification commands.
