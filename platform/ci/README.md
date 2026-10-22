# Platform CI and architectural guardrails

This directory holds the continuous-integration entry point and the
architectural guardrails for `platform/`, the production source root of the
BijMantra cell/shard fabric (ADR-003).

It contains no product code. Nothing here is imported by a cell or a gateway.

## What is here

| File | Purpose |
|---|---|
| `check_architecture_ratchets.py` | Confines direct wall-clock reads, outbound HTTP client construction, subprocess spawning, and ad-hoc stdout printing. |
| `check_clippy_ratchet.py` | Keeps `cargo clippy -- -D warnings` enforceable while pre-existing lint debt is paid down. |
| `run-workspace-tests.sh` | Provisions disposable PostgreSQL databases, then runs the whole workspace suite. |
| `check_env_semantics.py` | Runs the real gateway binaries and proves they agree on environment semantics. |
| `boundary/src/bin/oidc_smoke.rs` | Probes one running OIDC-only seedlot gateway with a provider-issued token; read-only and token-safe. |
| `check_cross_cell_dependencies.py` | Enforces the one-writer invariant as a graph property: no cell's dependency closure contains another cell. |
| `baselines/` | The recorded counts and lint pairs the two ratchets compare against. |

The GitHub Actions workflow that invokes all of this is `.github/workflows/platform.yml`
at the repository root.

## Why ratchets and not thresholds

`cargo clippy --workspace --all-targets --all-features -- -D warnings` is the
target state. It cannot be adopted whole on day one: the workspace carries
pre-existing lint debt concentrated in the compute cell's scientific kernels,
and clearing it inside a CI slice would mean rewriting numerical index loops
that no bounded slice has examined. A gate that is red on its first run is a
gate that gets ignored.

So both checks are **ratchets**. The committed baseline records the current
state. The check fails when a file gains occurrences, or when a file with none
starts emitting them. It does not fail when a file improves, and it prints the
improvement. That asymmetry lets the baseline shrink slice by slice without
blocking unrelated work, while any *new* violation is a hard failure.

Re-baselining is a reviewed change. The diff is the evidence that a violation
was accepted rather than introduced.

```bash
cargo test --manifest-path platform/Cargo.toml -p bij-gateway --bin oidc_smoke
make platform-oidc-checker-test

uv run python platform/ci/check_architecture_ratchets.py            # gate
uv run python platform/ci/check_architecture_ratchets.py --report   # current counts
uv run python platform/ci/check_architecture_ratchets.py --update   # re-baseline

uv run python platform/ci/check_clippy_ratchet.py
uv run python platform/ci/check_clippy_ratchet.py --update

uv run python platform/ci/check_cross_cell_dependencies.py           # gate
uv run python platform/ci/check_cross_cell_dependencies.py --report  # per-cell closure
```

### Live OIDC boundary smoke check

After starting the local identity fixture and the seedlot gateway with
`BIJMANTRA_DEV_TRUST_HEADERS=0`, pipe a fresh provider-issued access token to
the read-only smoke check:

```bash
read -rsp 'Paste a fresh access token: ' oidc_token
printf '\n'
printf '%s' "$oidc_token" | make platform-oidc-smoke
unset oidc_token
```

Override `OIDC_GATEWAY_URL` or `OIDC_SMOKE_LOT_ID` when the gateway uses a
different origin or lot identifier. The check requires header-only and
malformed-token requests to return 401, the bearer request to return a valid
list response, and adding forged tenant/actor headers not to change that
response. It reads the token only from stdin and never prints or persists it.

This is a live gateway-boundary check, not an automated browser login or an
identity-provider acceptance test. It neither issues tokens nor proves OTP,
TOTP, recovery, refresh, or revocation behavior. Rust's signed-token behavior
remains covered by `cargo test -p bij-gateway`.

Clippy **errors** are never baselined. Only warnings are. The gate also fails
closed when the workspace does not compile: a compile error means clippy never
analysed the packages behind it, so their warnings are absent from the output,
and treating that as progress would let a broken build shrink the baseline.
This is not hypothetical — the fail-closed rule was added after a Phase B
compile error made six real `identity_op` pairs in the compute cell look
cleared.

## Why one check is not a ratchet

`check_cross_cell_dependencies.py` is a plain gate, not a ratchet, and it will
stay one. A ratchet exists to let a workspace *start* in violation and shrink.
The one-writer invariant has never been violated: all ten cells depend only on
`bij-kernel`, `bij-db`, `bij-egress` and `bij-sandbox`, and no cell reaches
another. There is therefore no debt to grandfather, and a baseline here would
only create a way for the first violation to be accepted quietly.

The distinction that makes it a gate rather than a count is that it reads the
resolved dependency graph from `cargo tree`, not a set of source patterns. A
cell can be perfectly well-behaved at every call site and still hold another
cell's types; that is a fact about the graph, and only the graph answers it.
`disallowed-methods` in `platform/clippy.toml` cannot, by construction.

`--update` rewrites the recorded counts but **preserves** the
`rebaseline_notes` block. A note is the only record of *why* a count was
accepted rather than introduced, so dropping it on every re-baseline would
quietly erase the audit trail for earlier phases.

## The four architectural rules

Each rule defends something written down in the architecture documentation or
the operating instructions. None is cosmetic.

**`wall-clock-in-platform`** — reproducibility. Deterministic logic must not
read the wall clock implicitly. Phase B consolidated nine private
`real_now_secs()` copies into `platform/boundary/src/time.rs`, which was this
rule's intended owner at the time: the count fell from 10 sites to 1.

Phase E moved that ownership down into the kernel. The single approved adapter
is now `platform/kernel/src/clock.rs`, and the rule's scope is
`all-except-clock-adapter`, which exempts **that one file**. The exemption is
file-level on purpose: the whole kernel is *not* exempt, because a hidden
`SystemTime::now()` inside the admission gate would be the precise failure this
invariant exists to catch, and a crate-level waiver would hide it.

With the adapter in the kernel, `platform/boundary/src/time.rs` became a thin
delegation and the seedlot boundary's private duplicate `real_now_secs()` was
deleted, so the whole boundary layer now contributes zero. The count is 6, all
in the polyglot cell and two test binaries; the one production case,
`cells/polyglot/src/types.rs::now_millis`, measures an elapsed duration against
the wall clock and is recorded as remaining clock debt rather than fixed here,
because polyglot is outside Phase E's scope.

**`outbound-http-client-construction`** — no ambient authority. A cell must not
obtain network reach by constructing its own client. Destination policy, DNS
validation and address pinning belong to one egress boundary. Phase F moved
all eight sites (six retrieval adapters, two OIDC/JWKS) behind `platform/egress`,
so the count is 0 and `platform/egress` is the only scope exemption. The
exemption is the boundary crate, not a file or a symbol, so a client built
anywhere else fails the gate. Negative-tested by smuggling a
`reqwest::Client::builder()` into a retrieval module, which the gate rejected.

**`subprocess-spawn`** — failure isolation. Spawning a process grants ambient
authority. Every production spawn must sit behind an explicit sandbox policy
stating executable, environment, filesystem, network, resource and privilege
authority. Phase G moved the polyglot worker's spawn behind `platform/sandbox`,
which is the approved owner and the only exemption, so this rule reads 0. The
scope is production sources minus the sandbox, so a cell cannot obtain process
authority by building a `Command` itself.

**`test-subprocess-spawn`** — the same pattern scoped to integration test trees,
so test infrastructure stays counted rather than disappearing. Today: 1, the
seedlot backup/restore test driving podman. That test needs to talk to a
container runtime, so forcing it through the worker sandbox would be the wrong
shape, and counting it as production would have forced the worker invariant to
be weakened to accommodate it. The split keeps the distinction visible.

**`stdout-print-in-platform`** — observability. Gateway and cell code must
publish structured events carrying request, tenant, cell and outcome fields.
Ad-hoc printing cannot be queried, cannot be redacted, and cannot be
correlated. Today 38 call sites, almost all gateway `main` functions and the
campaign harness.

## Running the workspace suite

The persistence tests are deliberately destructive: they reset a schema with
`drop schema public cascade` and re-apply the owning cell's migrations. They
also refuse to skip — missing infrastructure fails the suite rather than
reporting a pass it was not earned. So "run the tests" means "provision
disposable infrastructure, then run the tests", and that provisioning is
explicit and reproducible.

```bash
ADMIN_URL=postgres://user:pass@127.0.0.1:5432/postgres \
NATS_URL=nats://127.0.0.1:4222 \
platform/ci/run-workspace-tests.sh
```

`--provision-only` prepares the databases and exits.

Every database it creates carries the `bijmantra_test_` prefix, which is the
same prefix the cell suites assert on before they will touch a schema. Roles are
created with the shape the runtime expects: the application role owns cell
schemas and is not a superuser, because superusers bypass row-level security;
the drainer roles are the documented narrow tenancy exception, able to cross
row-level security so they can read and mark a cell's own produced events, and
holding no table privileges so they can never read tenant data.

### Suites that could not be redirected, and what changed

1. **The container-level backup/restore test**
   (`cells/seedlot/tests/postgres_store.rs::backup_restore_preserves_acknowledged_entries`)
   shells out to `podman exec` against the named development container that
   `scripts/test-seedlot-postgres.sh` creates. It cannot run against an
   externally managed server. `make platform-test` and CI exclude it and print
   the exclusion. It remains a manual destructive test on the development
   topology and is not covered by any automated campaign today. On this machine
   it also fails on the `pg_dump`/`createdb` path, identically before and after
   the shared kit.

2. **`cells/polyglot/tests/postgres_store.rs`** hardcoded its drainer URL to a
   database named `polyglot`, with no environment override, so the suite could
   only be self-consistent against a runtime database and its drainer assertions
   could pass vacuously. The drainer URL is now derived from the suite's own
   disposable DSN, so the app role and the drainer role are in the same
   disposable database.

3. **`control/tests/org1_binding_readiness.rs`** hardcoded a maintenance
   database and the `seedlot_app` credentials, ignoring the variables its
   sibling honours.

Because of 2 and 3 this script used to provision the unprefixed `polyglot` and
`seedlot` databases behind an `ALLOW_FIXTURE_NAMED_DATABASES=1` escape hatch.
That hatch is gone: the tests no longer need an unprefixed database, and
keeping it would have let the harness provision a database its own tests
refuse. Every database this script creates now carries the `bijmantra_test_`
prefix that the suites require.

### The registry database is provisioned, not raced for

Both control test binaries used to create `control_registry_test` themselves
through a check-then-act sequence guarded by a *per-binary* `OnceLock`. Two
binaries starting together both observed "absent" and raced, and concurrent
`CREATE DATABASE` surfaces as a unique violation on `pg_database_datname_index`
rather than the duplicate-database code the tests handled — so the suite failed
intermittently. Provisioning moved here, and the tests now only consume what
this script prepared. The race is impossible by construction rather than
tolerated.

`bij-db` deliberately exposes no database-creation helper. Creation is the
harness's job, with the administrative connection it already holds; a helper in
the library would only invite a test to race for it again.

### Disposable databases are recreated, not merely created

A suite that resets its schema and then migrates can be interrupted between the
two, leaving tables in place with their migration bookkeeping dropped, because
the bookkeeping table lived in the schema that was just dropped. The next run
then failed with `relation ... already exists`. This script drops and recreates
each disposable database, which makes that state unreachable instead of
detecting or repairing it.
