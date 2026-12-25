# Third-party sources

## `codex/` — OpenAI Codex (REEVU's agentic backend runtime)

The Codex source tree is kept here as a **pinned, unmodified git submodule** —
it is the upstream agent runtime that powers REEVU via the Codex App Server
protocol (`codex app-server --listen stdio://`). See
`docs/2026-10-31-REEVU-codex.md` for the integration decision and
`docs/2026-10-31-REEVU-codex-stage1-implementation-plan.md` §5 for ownership.

- **Location rationale:** outside `aum-backend/` (not a member of its Cargo
  workspace) and outside `aum-reevu` (no fork; BijMantra code stays in the
  `aum-reevu` adapter under `aum-backend/capabilities/aum-reevu/src/runtime/codex/`).
- **Source pin** is the parent repository's gitlink. Check it with
  `git submodule status third_party/codex`. The tested development pin is
  `c38deaad741577294d6fc4769532ec6c3d07dc79`. Its locked `dev-small` build
  passed the worksheet loopback with an exact function catalog check on
  both model requests. See [B02 and B03](../docs/REEVU-AGENT-IMPLEMENTATION-PLAN.md)
  for the binary digest, CLI-only build recovery and scope of verification.
  Test each deployed executable with the
  [REEVU compatibility check](../aum-backend/capabilities/aum-reevu/README.md#usage-and-verification)
  before deploying it.
- **License:** Apache-2.0 — see `codex/LICENSE` and `codex/NOTICE` in the submodule.
- **Fresh clone:** `git submodule update --init third_party/codex`
  (full history; ~1 GB). The checkout was seeded from a local clone, but
  `.gitmodules` points at `https://github.com/openai/codex.git`.
- **Update the pin:** in `third_party/codex`, `git fetch origin --tags` and
  `git checkout rust-vX.Y.Z`, then commit the gitlink change here. No local
  modifications — if a patch is ever needed, that is a deliberate fork
  decision (see the REEVU-Codex decision doc §2), not an edit in place.
- **Not yet built by deployment:** `scripts/deploy_pilot.py` archives only
  `aum-backend` + `aum-frontend`, so the pilot still launches the host `codex`
  binary (`REEVU_CODEX_PROGRAM`, else `codex` on PATH) per agent turn.

### Build and check the pinned runtime

From the AuMaatiKaaya checkout, check that the submodule is clean and matches
the recorded revision. The following commands build the upstream CLI with its
own lockfile and exercise its App Server against a local Responses fixture.
No inference credentials or running BijMantra service are needed.

```bash
set -e
test "$(git rev-parse HEAD:third_party/codex)" = "$(git -C third_party/codex rev-parse HEAD)"
test -z "$(git -C third_party/codex status --porcelain)"
(
  cd third_party/codex/codex-rs
  cargo build --locked --profile dev-small -p codex-cli --bin codex --target-dir target
)
export REEVU_CODEX_PROGRAM="$PWD/third_party/codex/codex-rs/target/dev-small/codex"
(
  cd aum-backend
  unset REEVU_CODEX_API_KEY
  cargo test --locked -p aum-reevu --lib codex_app_server_runs_local_worksheet_tool -- --ignored
)
```

For service use, install the tested executable in a stable location and set
`REEVU_CODEX_PROGRAM` to its absolute path. Run the same check on any release
build before switching the service to it. The check verifies the tool catalog,
worksheet calculation and model-visible result. Hosted inference is separate.
