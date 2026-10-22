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

Keep network access behind typed clients and capability boundaries so prototype endpoints can be replaced by future cell gateways without page-level rewrites. Navigation filtering is user experience, not authorization; the backend runtime must enforce tenant, role, permission, policy, and data scope.

Do not copy API ownership or target topology from `backend/`. Architecture authority is in `/AGENTS.md` and `/.ai/decisions/ADR-001-rust-cellular-capability-fabric.md`.

Do not display repository inventory as completion or production-readiness evidence.
