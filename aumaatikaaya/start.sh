#!/usr/bin/env bash
# Local development supervisor. Never creates/removes databases or containers.
set -Eeuo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
BACKEND_ONLY=false
case "${1:-}" in
  --configure-ai)
    exec python3 "$ROOT/aum-backend/capabilities/aum-reevu/scripts/configure_nvidia.py" ;;
  --backend-only) BACKEND_ONLY=true ;;
  -h|--help)
    cat <<'HELP'
Usage: ./start.sh [--backend-only | --configure-ai]

Starts the Rust API on :8080, then the Bun/Vite frontend on :5656.
Use --backend-only if the frontend is already running. Ctrl+C stops only
processes launched here; the PostgreSQL container is left running.
--configure-ai securely prompts for and verifies the hosted NVIDIA API key.

Configuration (export variables, or put trusted Bash assignments in .env.dev):
  DATABASE_URL        Explicit PostgreSQL URL; otherwise inspect DB_CONTAINER
  DB_CONTAINER        Existing Podman PostgreSQL container (default: AuMatiKaya)
  FRONTEND_PORT       Vite port (default: 5656; strict, no silent port switching)
  START_TIMEOUT       Seconds per build/service startup phase (default: 900)
  JWT_SECRET          Optional; otherwise generated once in .dev/jwt-secret
  RUST_LOG            Default: info,sqlx::postgres::notice=warn
  AUM_RUN_MIGRATIONS  Default: true (backend applies its existing migrations)
  REEVU_OLLAMA_CONTAINER  Optional existing Podman Ollama container to start
  REEVU_CODEX_ENABLED     Set to 1 with a backend service key or Responses base URL
  REEVU_RESEARCH_DATABASE_URL  Dedicated aum_reevu_reader connection for research tools

Requires Bash, Cargo, Bun (unless --backend-only), curl, Python 3, flock,
setsid, tail, and grep. Podman is required only without DATABASE_URL.
Logs: .dev/build.log, .dev/backend.log, .dev/frontend.log.
Compiler warnings are kept in build.log; build failures are printed.
No in-memory database fallback.
HELP
    exit 0 ;;
  '') ;;
  *) printf 'Unknown argument: %s (see --help)\n' "$1" >&2; exit 2 ;;
esac
(( $# <= 1 )) || { printf 'Too many arguments (see --help)\n' >&2; exit 2; }

info() { printf '[dev] %s\n' "$*"; }
die() { printf '[dev] ERROR: %s\n' "$*" >&2; exit 1; }
require() { command -v "$1" >/dev/null || die "Missing command: $1"; }

# This is a private, operator-controlled shell file, not a frontend Vite env file.
if [[ -f "$ROOT/.env.dev" ]]; then
  set -a
  # shellcheck source=/dev/null
  source "$ROOT/.env.dev"
  set +a
fi
export AUM_ENV=${AUM_ENV:-development}
[[ "$AUM_ENV" == development ]] || die 'This launcher is for AUM_ENV=development only.'
export AUM_AUTH_MODE=${AUM_AUTH_MODE:-local}
export RUST_LOG=${RUST_LOG:-info,sqlx::postgres::notice=warn}
export RUST_BACKTRACE=${RUST_BACKTRACE:-1}
export AUM_RUN_MIGRATIONS=${AUM_RUN_MIGRATIONS:-true}
export FRONTEND_PORT=${FRONTEND_PORT:-5656}
DB_CONTAINER=${DB_CONTAINER:-AuMatiKaya}
START_TIMEOUT=${START_TIMEOUT:-900}
[[ "$START_TIMEOUT" =~ ^[1-9][0-9]*$ ]] || die 'START_TIMEOUT must be a positive integer.'
[[ "$FRONTEND_PORT" =~ ^[1-9][0-9]{0,4}$ ]] && (( FRONTEND_PORT <= 65535 )) || die 'Invalid FRONTEND_PORT.'
[[ "$FRONTEND_PORT" != 8080 ]] || die 'FRONTEND_PORT cannot be the backend port 8080.'

for cmd in cargo curl python3 flock setsid tail grep; do require "$cmd"; done
if ! "$BACKEND_ONLY"; then require bun; fi
umask 077
mkdir -p "$ROOT/.dev"
exec 9>"$ROOT/.dev/run.lock"
flock -n 9 || die 'Another start.sh is running in this checkout.'

check_port() {
  python3 - "$1" <<'PY'
import socket
import sys

try:
    with socket.socket() as sock:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        sock.bind(("0.0.0.0", int(sys.argv[1])))
except OSError:
    sys.exit(1)
PY
}
check_port 8080 || die 'Port 8080 is occupied. Stop that listener first; this script will not kill it.'
if ! "$BACKEND_ONLY"; then
  check_port "$FRONTEND_PORT" || die "Port $FRONTEND_PORT is occupied. Use ./start.sh --backend-only to keep your existing frontend."
  [[ -x "$ROOT/aum-frontend/node_modules/.bin/vite" ]] || die 'Frontend dependencies missing. Run: cd aum-frontend && bun install'
fi

if [[ -z "${DATABASE_URL:-}" ]]; then
  require podman
  running=$(podman inspect --format '{{.State.Running}}' "$DB_CONTAINER") || die "Cannot inspect container $DB_CONTAINER. Set DB_CONTAINER or DATABASE_URL."
  if [[ "$running" != true ]]; then
    info "Starting existing database container $DB_CONTAINER (no recreation)."
    podman start "$DB_CONTAINER" >/dev/null
  fi
  # Parse inspect JSON without printing credentials; quote special URL characters.
  DATABASE_URL=$(podman inspect "$DB_CONTAINER" | python3 -c '
import json, sys
from urllib.parse import quote

container = json.load(sys.stdin)[0]
env = dict(item.split("=", 1) for item in container["Config"].get("Env", []) if "=" in item)
user = env.get("POSTGRES_USER", "postgres")
database = env.get("POSTGRES_DB", user)
password = env.get("POSTGRES_PASSWORD", "")
ports = container.get("NetworkSettings", {}).get("Ports", {}).get("5432/tcp") or []
if not ports:
    sys.exit("PostgreSQL container has no published 5432/tcp port; set DATABASE_URL explicitly.")
if not password:
    sys.exit("No POSTGRES_PASSWORD in container environment; set DATABASE_URL explicitly (e.g. password-file setups).")
binding = next((p for p in ports if p.get("HostIp") in ("127.0.0.1", "0.0.0.0", "")), ports[0])
host = binding.get("HostIp") or "127.0.0.1"
host = {"0.0.0.0": "127.0.0.1", "::": "::1"}.get(host, host)
if ":" in host:
    host = "[" + host + "]"
print("postgresql://{}:{}@{}:{}/{}".format(quote(user, safe=""), quote(password, safe=""), host, binding["HostPort"], quote(database, safe="")))
') || die 'Cannot derive DATABASE_URL from container. Export an explicit URL instead.'
  info "Using published PostgreSQL port from $DB_CONTAINER; credentials are not printed."
fi
export DATABASE_URL
# TCP preflight only. Actual credentials/schema are checked by backend startup.
python3 - <<'PY' || die 'PostgreSQL is not reachable. Check the container/host port and DATABASE_URL.'
import os, socket, sys, time
from urllib.parse import urlsplit

try:
    url = urlsplit(os.environ["DATABASE_URL"])
    if url.scheme not in ("postgres", "postgresql") or not url.hostname or not url.path.strip("/"):
        raise ValueError()
    host, port = url.hostname, url.port or 5432
except ValueError:
    sys.exit("Invalid DATABASE_URL: expected postgres://user:password@host:port/database")
for attempt in range(30):
    try:
        with socket.create_connection((host, port), timeout=1):
            print(f"[dev] PostgreSQL TCP reachable at {host}:{port} (authentication checked by backend).")
        break
    except OSError:
        if attempt == 29:
            sys.exit("PostgreSQL TCP connection timed out.")
        time.sleep(1)
PY

if [[ -z "${JWT_SECRET:-}" ]]; then
  if [[ ! -s "$ROOT/.dev/jwt-secret" ]]; then
    python3 -c 'import secrets; print(secrets.token_hex(32))' >"$ROOT/.dev/jwt-secret"
  fi
  chmod 600 "$ROOT/.dev/jwt-secret"
  JWT_SECRET=$(<"$ROOT/.dev/jwt-secret")
fi
export JWT_SECRET

if [[ -n "${REEVU_OLLAMA_CONTAINER:-}" ]]; then
  require podman
  running=$(podman inspect --format '{{.State.Running}}' "$REEVU_OLLAMA_CONTAINER") || die "Cannot inspect REEVU container $REEVU_OLLAMA_CONTAINER. See aum-backend/capabilities/aum-reevu/README.md."
  if [[ "$running" != true ]]; then
    info "Starting existing REEVU model container $REEVU_OLLAMA_CONTAINER."
    podman start "$REEVU_OLLAMA_CONTAINER" >/dev/null
  fi
  info 'REEVU Ollama container is running; model readiness is reported by /api/v2/chat/status.'
fi
if [[ "${REEVU_CODEX_ENABLED:-}" =~ ^(1|true)$ && -n "${REEVU_CODEX_BASE_URL:-}${REEVU_CODEX_API_KEY:-}" ]]; then
  info 'REEVU Codex service configured. See /api/v2/chat/status for available tools.'
elif [[ -n "${NVIDIA_API_KEY:-}" && -n "${NVIDIA_MODEL:-}" ]]; then
  info "REEVU hosted NVIDIA model configured: $NVIDIA_MODEL (no local model required)."
elif [[ -z "${OLLAMA_URL:-}${OPENAI_API_KEY:-}${GROQ_API_KEY:-}${GEMINI_API_KEY:-}${ANTHROPIC_API_KEY:-}" ]]; then
  info 'REEVU AI is not configured yet. Run ./start.sh --configure-ai privately in your terminal.'
fi

PIDS=()
TAILS=()
cleanup() {
  local status=$?
  trap - EXIT INT TERM
  info 'Stopping processes launched by this script; database left running.'
  local pid
  for pid in "${PIDS[@]}"; do kill -TERM -- "-$pid" 2>/dev/null || true; done
  for pid in "${TAILS[@]}"; do kill "$pid" 2>/dev/null || true; done
  # Bound shutdown even if a compiler, API, or frontend ignores SIGTERM.
  local deadline=$((SECONDS + 5))
  while (( SECONDS < deadline )); do
    local alive=false
    for pid in "${PIDS[@]}"; do
      if kill -0 -- "-$pid" 2>/dev/null; then alive=true; fi
    done
    "$alive" || break
    sleep 0.2
  done
  for pid in "${PIDS[@]}"; do kill -KILL -- "-$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]}" "${TAILS[@]}"; do wait "$pid" 2>/dev/null || true; done
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

launch() {
  local name=$1 directory=$2
  shift 2
  local log="$ROOT/.dev/$name.log"
  : >"$log"
  (
    cd "$directory"
    exec setsid "$@"
  ) >"$log" 2>&1 9>&- &
  SERVICE_PID=$!
  PIDS+=("$SERVICE_PID")
  if [[ "$name" != build ]]; then
    tail -n +1 -F "$log" 9>&- &
    TAILS+=("$!")
  fi
}

build_backend() {
  info 'Building backend (compiler diagnostics: .dev/build.log).'
  # Keep Cargo artifact JSON separate from human-readable compiler diagnostics.
  # Use Cargo's actual executable path, including any custom target directory.
  launch build "$ROOT/aum-backend" bash -c \
    'exec cargo build -p aum-wiring --bin aum-wiring --message-format=json-render-diagnostics > "$1"' \
    _ "$ROOT/.dev/build-artifacts.jsonl"
  local pid=$SERVICE_PID deadline=$((SECONDS + START_TIMEOUT))
  local next_notice=$((SECONDS + 15))
  while kill -0 "$pid" 2>/dev/null; do
    (( SECONDS < deadline )) || die "Backend build timed out after ${START_TIMEOUT}s. See .dev/build.log."
    if (( SECONDS >= next_notice )); then
      info 'Still building backend; progress and diagnostics: .dev/build.log'
      next_notice=$((SECONDS + 15))
    fi
    sleep 0.2
  done
  local status=0
  wait "$pid" || status=$?
  PIDS=()
  if (( status != 0 )); then
    tail -n 80 "$ROOT/.dev/build.log" >&2
    die "Backend build failed (exit $status). See .dev/build.log."
  fi
  BACKEND_BIN=$(python3 - "$ROOT/.dev/build-artifacts.jsonl" <<'PY'
import json, sys

executable = None
with open(sys.argv[1]) as artifacts:
    for line in artifacts:
        message = json.loads(line)
        if (message.get("reason") == "compiler-artifact"
                and message.get("target", {}).get("name") == "aum-wiring"
                and "bin" in message.get("target", {}).get("kind", [])
                and message.get("executable")):
            executable = message["executable"]
if not executable:
    sys.exit("Cargo did not report an aum-wiring executable.")
print(executable)
PY
  ) || die 'Cannot locate backend executable. See .dev/build.log and .dev/build-artifacts.jsonl.'
  [[ -x "$BACKEND_BIN" ]] || die "Backend executable is not runnable: $BACKEND_BIN"
  if grep -q '^warning:' "$ROOT/.dev/build.log"; then
    info 'Backend build succeeded with compiler warnings (not startup errors); details: .dev/build.log'
  else
    info 'Backend build succeeded.'
  fi
}

wait_ready() {
  local name=$1 pid=$2 url=$3 deadline=$((SECONDS + START_TIMEOUT))
  local next_notice=$((SECONDS + 15))
  while (( SECONDS < deadline )); do
    if ! kill -0 "$pid" 2>/dev/null; then
      local status=0
      wait "$pid" || status=$?
      tail -n 60 "$ROOT/.dev/$name.log" >&2
      die "$name exited before becoming healthy (exit $status). See .dev/$name.log."
    fi
    if curl --noproxy '*' --fail --silent --max-time 2 "$url" >/dev/null; then
      info "$name ready: $url"
      return
    fi
    if (( SECONDS >= next_notice )); then
      info "Waiting for $name (build/startup); live output above, log: .dev/$name.log"
      next_notice=$((SECONDS + 15))
    fi
    sleep 1
  done
  die "$name did not become healthy within ${START_TIMEOUT}s. See .dev/$name.log; raise START_TIMEOUT for a cold Rust build."
}

build_backend
info 'Starting backend: aum-wiring'
info "Database mode enabled. AUM_RUN_MIGRATIONS=$AUM_RUN_MIGRATIONS (no memory fallback)."
launch backend "$ROOT/aum-backend" "$BACKEND_BIN"
wait_ready backend "$SERVICE_PID" http://127.0.0.1:8080/health
if ! "$BACKEND_ONLY"; then
  # Frontend tooling does not need database/JWT or hosted inference credentials.
  launch frontend "$ROOT/aum-frontend" env -u DATABASE_URL -u WORKER_DATABASE_URL -u MIGRATOR_DATABASE_URL -u JWT_SECRET \
    -u REEVU_CODEX_API_KEY -u REEVU_RESEARCH_DATABASE_URL -u REEVU_CODEX_BASE_URL -u REEVU_SCIENTIFIC_LIBRARY_INDEX \
    -u NVIDIA_API_KEY -u OPENAI_API_KEY -u GEMINI_API_KEY -u GROQ_API_KEY -u ANTHROPIC_API_KEY \
    bun run dev --host 127.0.0.1 --port "$FRONTEND_PORT" --strictPort
  wait_ready frontend "$SERVICE_PID" "http://127.0.0.1:$FRONTEND_PORT/"
fi
info "READY — Backend: http://localhost:8080/health | Frontend: http://localhost:$FRONTEND_PORT"
info 'Watching for crashes. Keep this terminal open; Ctrl+C stops the app.'
while true; do
  for pid in "${PIDS[@]}"; do
    if ! kill -0 "$pid" 2>/dev/null; then
      status=0
      wait "$pid" || status=$?
      die "A dev service exited (PID $pid, exit $status). Check .dev/backend.log and .dev/frontend.log."
    fi
  done
  sleep 1
done
