# REEVU agent runtime and advisory chat

Open `/reevu` after signing in. The full page and assistant panel use the
same authenticated `/api/v2/chat/` and `/api/v2/chat/stream` endpoints. Check
`GET /api/v2/chat/status` for configured modes and
`GET /api/v2/reevu/tools/specs` for the caller's actual catalog and input schemas.

## Using the tools

- **Direct tools** work without any inference provider. Attach a worksheet,
  select **Tools**, choose **Read spreadsheet**, set the attachment and limit,
  then add **Export Excel** with the automatic source. Send to download just
  the returned rows. To summarize a whole supplied column, select **Calculate
  statistics** and specify the attachment and column explicitly.
- **Codex agent** is available when the server has a Codex service configuration.
  The Codex App Server requests tools from the same dispatcher as direct calls.
  The configured model receives the question, selected context and previews,
  supplied images, and bounded excerpts of tool outputs. This can include
  authorized organization data. The initial prompt excludes the extracted
  file tables. Download bytes stay out of tool replies to the model.
- **Advisory chat** sends bounded context and previews to the selected chat
  provider. This mode has no tools. No failed request is silently retried using
  another mode or provider.

For example, send this JSON to `POST /api/v2/chat/` with a bearer token.

```json
{
  "message": "Summarize these yields",
  "tool_calls": [
    {"name": "calculate_statistics", "arguments": {"values": [3, 5, 7]}},
    {"name": "generate_report", "arguments": {"title": "Yield summary"}}
  ]
}
```

For agent selection, omit `tool_calls` and set `allow_tools` to `true`. Omitting
both selects advice. A tool request cannot override server provider or model
settings. The response includes the answer, request ID, ordered `tool_results`
and `database_tools_used`. The SSE adapter emits `start`, completed `tool_result`
events and a final `chunk` after generation. It does not stream individual tokens.
The compatibility chat and direct tool routes use this same execution boundary.
Process restart and interruption by client-supplied thread IDs are unavailable.

## Server configuration

The Codex source is an unmodified submodule under
[`third_party/codex`](../../../third_party/README.md). Run a compatible
`codex app-server --listen stdio://` executable via `PATH` or
`REEVU_CODEX_PROGRAM`. Test the deployed binary with the loopback check below.
The backend starts a separate ephemeral process and empty working directory per
agent request. It clears the inherited environment and disables environment
access, shell, local image viewing, web search, hooks, apps and memory.
Unrecognized server requests are rejected. Only matched thread and turn IDs
may dispatch the caller's `bijmantra_*` tools. The desktop account, external
MCP servers and old thread mappings are never reused.

Configure these backend settings and restart the backend.

| Setting | Meaning |
| --- | --- |
| `REEVU_CODEX_ENABLED=1` | Enables the adapter with an explicit service key or endpoint. |
| `REEVU_CODEX_BASE_URL` | Responses-compatible base URL, including any API version prefix. Use HTTPS or loopback HTTP. A service key alone selects `https://api.openai.com/v1`. |
| `REEVU_CODEX_API_KEY` | Dedicated backend secret for the configured Responses endpoint. Omit only if the endpoint needs no key. |
| `REEVU_CODEX_MODEL` | Model ID supported by that endpoint. |
| `REEVU_CODEX_REASONING_EFFORT` | Optional effort supported by that model. |
| `REEVU_RESEARCH_DATABASE_URL` | Separate read-only login on the same PostgreSQL host or socket, port and explicit database as the application. |
| `REEVU_SCIENTIFIC_LIBRARY_INDEX` | Optional server file containing public or explicitly shared publication metadata. |

`capabilities.codex` reports configuration. A completed turn verifies process
and inference availability. The agent requires Responses tool calls. A Chat
Completions-only provider can still serve advisory requests. Do not put keys
in `VITE_*` variables, client settings or committed files. The admin-only
`/api/v2/reevu/config/reload` refreshes advisory providers only.

## Data access and migration

1. Run the `migrate` binary with only `MIGRATOR_DATABASE_URL` set for database
   access. Unset `DATABASE_URL` because it takes precedence. This applies
   [private storage policies](migrations/002_private_agent_data.sql). Existing
   conversations without verified ownership stay inaccessible. Former global
   thread mappings are quarantined. No automatic ownership backfill is safe.
2. Apply [application grants](../../scripts/provision_roles.sql). Run the service
   with `AUM_RUN_MIGRATIONS=false`, `DATABASE_URL` for `aum_runtime` and a
   separate `WORKER_DATABASE_URL` for `aum_worker`. A role that bypasses
   row security cannot access this storage through the application.
3. To enable PostgreSQL reads, have the database administrator apply
   [research permissions](../../scripts/provision_reevu_research.sql) after
   migrations. Set a secret for `aum_reevu_reader` separately and configure
   `REEVU_RESEARCH_DATABASE_URL`. The reader uses read-only transactions and
   the approved security-barrier views in `reevu_research`. The connection
   checks reject missing RLS, unexpected privileges and mismatched targets.
   Reads across pages can observe updates between queries. They do not share
   a single database snapshot.
   Without a verified pool, database tools are unavailable. File and compute
   tools remain available. No tool takes a database URL, tenant ID, SQL or a
   server filesystem path from a model.
4. To roll back, first disable the agent and database tools. Keep the owner
   policies and receipts intact. Earlier unscoped binaries must not be used to
   access the private tables.

The gateway resolves identity, tenant and grants. Research reads recheck
membership around the read and before returning an agent answer. Accessions
and linked readings require `germplasm:accession:read`. Sample counts require
`genotyping.read`. Tool discovery and execution enforce the same restrictions.
The optional shared library is an array of objects with unique `id`, `title`,
`source`, `status` and optional `summary` strings, at most 8 MiB total. Every
member can search it. Never point it at private organization material.

Conversations, messages, read state, cases, user-supplied events, tasks and
feedback are partitioned by tenant, issuer and subject. Tool receipts have a
separate append-only store. They include owner, request, step, tool, outcome,
time, elapsed milliseconds, source IDs and revisions when available, and
SHA-256 digests of arguments and successful results. Raw files and prompts
are excluded. A failed receipt insert withholds the result. A receipt alone
cannot reproduce a finding without the original inputs. In-memory development
does not persist receipts. Chat generation does not automatically save
conversations. The browser excludes file and tool turns from durable history.

## Files and execution limits

The browser extracts visible Excel data (XLSX/XLS), CSV/TSV, PDF text, DOCX
body text and common text formats. The server receives request-local data
under `task_context.files` matched by ID to `attached_context`. No OCR or
formula evaluation runs. Formula text may include a cached value. Exports
preserve supplied values as literals. Formatting and macros are excluded.
Unreadable files stay metadata-only. Truncated results cover supplied rows only.

- Up to six calls per turn, 15 seconds per tool and 120 seconds per agent turn.
  The service admits four concurrent tool turns and one advisory inference.
- 12 MiB HTTP body, up to 12 worksheet tabs, 10,000 data rows per sheet,
  128 columns and 150,000 supplied cells per workbook. Document text is
  bounded to 2 MiB. PDF extraction covers up to 30 pages.
- Spreadsheet pages expose at most 100 data rows. `offset` starts at zero
  after the header. Each tool returns at most 512 KiB of structured output.
  At most 8,000 characters per result reach Codex, with partial results marked.
  Downloads are at most 4 MiB each and 16 MiB combined after Base64 encoding.
- Discovery, file inspection, worksheet and document reads, descriptive
  statistics, charts (SVG), Excel exports and text reports work independently
  of research access. Authorized records, trials, observations, traits,
  ontology and publication searches depend on the configured stores.
  There are no model-driven database writes or approvals.

## Advisory inference on the Contabo VPS

The VPS runs the app and PostgreSQL; inference is delegated to NVIDIA NIM.
The selected model is `nvidia/nemotron-3.5-super-vl-120b-a12b`, using
`https://integrate.api.nvidia.com/v1/chat/completions`. No local model is required.

From `aumaatikaaya/`, run:

```bash
./start.sh --configure-ai
```

Enter the NVIDIA API key at the hidden terminal prompt, not in chat or a shell
command argument. This verifies the model catalog and sends **one short test
prompt**, which may consume provider credits. Only after a final answer succeeds
does it save the key in ignored `.env.dev` with file mode `600`, preserving
unrelated settings and disabling the old local-model settings. Restart the dev
launcher afterward. Do not use `VITE_*` variables for secrets; the launcher also
removes inference/database/JWT credentials from the frontend tooling environment.

Server configuration uses `NVIDIA_API_KEY`, `NVIDIA_MODEL`, optional
`NVIDIA_BASE_URL`, `REEVU_PROVIDER_TIMEOUT_SECS` (90s in the setup helper), and
`REEVU_CLOUD_MAX_OUTPUT_TOKENS` (default 1024, bounded to 64–4096). Hosted requests
are not automatically retried or sent to another provider. Readiness validates
the selected model against the remote catalog, cached for 60 seconds; a catalog
check alone is not proof of inference entitlement or remaining credits.

For this Nemotron model, `chat_template_kwargs.enable_thinking=false` requests a
final answer directly, rather than spending the output budget entirely on
reasoning. Private `reasoning`/`reasoning_content` fields are not rendered.
The model supports vision. This app path now forwards up to 4 caller-supplied
image attachments (HTTPS URLs or image data URLs, <= 6 MB each) to the hosted
model as multimodal content. Video payloads are not accepted by this path;
other advisory providers remain text-only.

References: [NVIDIA's model-specific reasoning/API guide](https://docs.nvidia.com/nim/large-language-models/2.0.13/get-started/advanced/get-started-nemotron-3.5-super-vl.html)
and [hosted model catalog](https://integrate.api.nvidia.com/v1/models).

OpenCode and Reflection/Beam keys are **not automatically imported or used**.
OpenCode Console serves different API families by model, and free-tier models
may reject non-OpenCode clients even with a key; see its
[inference documentation](https://opencode.ai/v2/docs/console/api/inference/).
Another provider needs its exact API endpoint, supported model, and explicit
selection before integration; no implicit credential reuse or paid failover.

## Optional local model setup (not used on the CPU-only VPS)

For a CPU development machine, Qwen3 4B Instruct through Ollama avoids cloud credentials
and sends no prompts to a cloud provider. It is not a scientific authority.
Expect slower responses than a hosted/GPU model. Allow roughly 10 GB disk space
for the runtime/model and up to 10 GB RAM for this container.

```bash
podman run -d --name aum-reevu-ollama \
  -p 127.0.0.1:11434:11434 -v aum-reevu-models:/root/.ollama \
  --cpus 6 --memory 10g \
  -e OLLAMA_NUM_PARALLEL=1 -e OLLAMA_MAX_LOADED_MODELS=1 \
  -e OLLAMA_CONTEXT_LENGTH=4096 docker.io/ollama/ollama:latest
podman exec aum-reevu-ollama ollama pull qwen3:4b-instruct-2507-q4_K_M
```

`latest` above is a development convenience, not a production image pin.
Reuse an existing container rather than recreating it or deleting its volume.
If rootless Podman cannot reach its systemd user bus (`sd-bus` error), create
this container with `podman --cgroup-manager=cgroupfs run ...` instead; no global
Podman configuration change is required.
Add these trusted Bash assignments to `aumaatikaaya/.env.dev`, then restart
`aumaatikaaya/start.sh`:

```bash
REEVU_OLLAMA_CONTAINER=aum-reevu-ollama
OLLAMA_URL=http://127.0.0.1:11434
OLLAMA_MODEL=qwen3:4b-instruct-2507-q4_K_M
REEVU_PROVIDER_TIMEOUT_SECS=180
REEVU_OLLAMA_NUM_THREADS=4
REEVU_OLLAMA_MAX_OUTPUT_TOKENS=256
```

The launcher starts the existing model container when needed and leaves it and
its model volume running/intact on Ctrl+C. `podman stop aum-reevu-ollama` stops
inference without deleting the model. Model availability is checked against
Ollama's installed-model list, not inferred from an environment variable alone.
Use the explicit **Instruct** tag above, not the generic `qwen3:4b` thinking
variant: the latter's chat template can emit deliberations even with thinking
disabled. Four inference threads avoid oversubscribing this CPU-limited runtime.
The local default output cap is 256 tokens; capped answers carry a continuation
notice. Models stay warm for 30 minutes, and timeouts are not automatically
retried (which would repeat expensive inference).

Other existing cloud providers remain server-configured through `OPENAI_API_KEY`,
`GROQ_API_KEY`, `GEMINI_API_KEY`, or `ANTHROPIC_API_KEY` plus the corresponding
`*_MODEL`. Keep keys out of frontend/Vite variables, source control, and chat.
The canonical path uses the selected configured provider; it does not silently
send a failed request to a different provider. There is no template fallback.

## Usage and verification

Message length is limited to 4,000 characters and the combined message and
context to 14,000 characters, with at most ten history entries. Usage counts
are per caller and tenant for the current process. No daily quota or token
accounting is enforced.

Run from `aum-backend/`. The last check uses `REEVU_CODEX_PROGRAM` or
`codex` on PATH and a loopback Responses fixture without hosted inference.
See [building the pinned executable](../../../third_party/README.md#build-and-check-the-pinned-runtime).

```bash
cargo test --locked -p aum-reevu
cargo test --locked -p aum-gateway --lib membership_recheck
cargo test --locked -p aum-wiring --test smoke -- reevu_ config_reload optimization_status --test-threads=1
cargo test --locked -p aum-reevu --lib codex_app_server_runs_local_worksheet_tool -- --ignored
```

For the [browser and database integration check](../../../scripts/check-reevu-agent.mjs),
use Node 24, Bun, Chromium from the frontend E2E dependencies, local PostgreSQL
tools and the same Codex binary. Run as a non-root user from the AuMaatiKaaya
checkout. Build the frontend for local authentication with a same-origin API.

```bash
(cd aum-backend && cargo build --locked -p aum-wiring --bin aum-wiring --bin migrate)
(cd aum-frontend && bun run build)
node scripts/check-reevu-agent.mjs
```

An optional first argument selects a different frontend build directory.
The check starts a private PostgreSQL cluster on a temporary Unix socket,
a local API and a scripted Responses service. It verifies a synthetic
562-row workbook download, original column order, provider-free CSV export,
tenant isolation, durable receipts and grant revocation during generation.
It ignores deployment database URLs and provider keys.

PostgreSQL tests are opt-in. Use a fresh disposable database for each test.
`AUM_TEST_DATABASE_URL` must select its non-superuser, non-bypass owner.
The reader test also needs `REEVU_TEST_RESEARCH_ADMIN_URL` and
`REEVU_TEST_RESEARCH_READER_URL` in a disposable cluster. It creates roles
and deliberately changes grants. Never run these checks on application data.

```bash
cargo test --locked -p aum-reevu --test agent_storage -- --include-ignored
cargo test --locked -p aum-reevu --test domain_tools pg_research_views_and_reader_permissions -- --ignored
```

The optional live service tests require explicit `REEVU_CODEX_LIVE=1`,
an enabled service configuration and the test runner's `--ignored` option.
They send synthetic requests and may consume provider credits.
