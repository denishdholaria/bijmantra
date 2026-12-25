#!/usr/bin/env bash
# Regenerate TypeScript contract bindings from aum-contracts (ts-rs).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/../aum-frontend/src/types/generated"
mkdir -p "$OUT"
TS_RS_EXPORT_DIR="$OUT" cargo test -p aum-contracts
echo "Generated bindings in $OUT"
