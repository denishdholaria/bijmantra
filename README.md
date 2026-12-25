# Merry Christmas! 

---

# BijMantra / AuMaatiKaaya

> **UNDER DEVELOPMENT**

AuMaatiKaaya is the active production-track development workspace for BijMantra. It contains a capability-first Rust backend and a React/TypeScript frontend prototype.

The repository is under active development. Passing builds and tests are not a production-readiness claim. Backend authorization, tenant boundaries, migrations, persistence, and deployment configuration must be reviewed for each release.

## Repository layout

- [`aum-backend/`](aum-backend/) - Rust workspace for capabilities and shared infrastructure.
  - `capabilities/` - domain capability implementations, with migrations in each owning crate's `migrations/` directory.
  - `hrleem/` - cross-cutting infrastructure and runtime wiring.
  - `tools/` - workspace validation and schema tools.
- [`aum-frontend/`](aum-frontend/) - React/TypeScript frontend prototype built with Bun and Vite.
- [`docs/`](docs/) - architecture, operations, API, and development documentation.
- [`module-assurance/`](module-assurance/) - module readiness and assurance registry.
- [`start.sh`](start.sh) - supervised local backend and frontend launcher.

## Architecture

AuMaatiKaaya uses a capability-first modular monorepo following the Vegas Principle:

- Business rules remain in their owning capability.
- Cross-capability interactions use explicit contracts.
- Backend enforcement is the authority for authentication, authorization, tenancy, and data scope.
- The Rust backend is the active production-track backend.
- The frontend is an active UI prototype and must not be treated as an authorization boundary.

See [`AGENTS.md`](AGENTS.md) for repository engineering rules and [`docs/engineering-skills.md`](docs/engineering-skills.md) for project workflow skills.

## Prerequisites

- Rust toolchain
- Bun 1.4.2, as pinned by `aum-frontend/package.json`
- PostgreSQL, or an existing Podman container with PostgreSQL
- Bash, Python 3, curl, `flock`, `setsid`, `tail`, and `grep`

For the managed local launcher, Podman is required only when `DATABASE_URL` is not set.

## Quick start

Install frontend dependencies once:

```bash
cd aum-frontend
bun install
cd ..
```

If needed, copy and optionally customize the local environment file:

```bash
cp .env.dev.example .env.dev
```

Start the backend and frontend. The launcher uses an existing PostgreSQL container by default, discovers its published port and credentials, applies migrations, and generates a private local JWT secret:

```bash
./start.sh
```

PostgreSQL startup requires separate `DATABASE_URL` and `WORKER_DATABASE_URL` values for the API and search-worker roles. Configure both through `.env.dev` or exported environment variables before using `./start.sh`.

The default development endpoints are:

- Frontend: `http://localhost:5656`
- Backend: `http://localhost:8080`
- Health: `http://localhost:8080/health`

Useful launcher options:

```bash
./start.sh --backend-only
./start.sh --configure-ai
./start.sh --help
```

`start.sh` stops processes it launches but leaves PostgreSQL running. Use a local or disposable database; backend startup applies migrations by default.

## Manual development

Backend:

```bash
cd aum-backend
cargo build --workspace
cargo run -p aum-wiring --bin aum-wiring
```

Frontend:

```bash
cd aum-frontend
bun install
bun run dev
```

Configure `DATABASE_URL`, `WORKER_DATABASE_URL`, `JWT_SECRET`, `AUM_ENV=development`, and `AUM_AUTH_MODE=local` for manual backend startup. See [`aum-backend/README.md`](aum-backend/README.md) and [`docs/developer-onboarding.md`](docs/developer-onboarding.md).

## Validation

Backend checks:

```bash
cd aum-backend
cargo fmt --all -- --check
cargo build --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --locked -p check-boundaries
```

Frontend checks:

```bash
cd aum-frontend
bun install
bun run typecheck
bun run lint
bun run test:run
bun run build
```

Database-backed and browser tests need isolated configuration. Follow [`docs/operations-runbook.md`](docs/operations-runbook.md) and never point destructive tests at shared or production data.

## Documentation

- [Backend README](aum-backend/README.md)
- [Frontend README](aum-frontend/README.md)
- [Developer onboarding](docs/developer-onboarding.md)
- [Operations runbook](docs/operations-runbook.md)
- [API reference](docs/api-reference.md)
- [Search architecture](docs/search-architecture.md)
- [Security review](docs/security-review.md)
- [Module assurance registry](module-assurance/README.md)
