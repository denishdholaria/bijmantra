#!/usr/bin/env bash
# Seedlot performance smoke (Phase 7C) against the provisional ADR-002 bar:
# p95 < 300 ms for seedlot operations (measured on a local idle gateway).
#
# This is a smoke, not a benchmark: it exercises the real write + read path
# with a small burst and reports p50/p95/p99. Real-workload remeasurement
# (`requires_decision`) replaces these numbers before product acceptance.
#
# Usage: scripts/perf-smoke.sh [requests] [gateway_port]
set -euo pipefail

REQUESTS="${1:-100}"
PORT="${2:-8080}"
BASE="http://127.0.0.1:${PORT}/api/v2/seed-inventory/adjustments"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

curl -s -m 3 "http://127.0.0.1:${PORT}/health" >/dev/null || {
  echo "gateway not reachable; start it first" >&2; exit 1; }

echo "burst: ${REQUESTS} writes (idempotent keys), 1 read per write"
for i in $(seq 1 "$REQUESTS"); do
  START=$(date +%s%N)
  curl -s -o /dev/null -m 10 -X POST "$BASE" \
    -H 'content-type: application/json' \
    -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' \
    -d "{\"seedLotDbId\":\"lot.perf\",\"quantityScaled\":${i},\"unit\":\"g\",\"adjustmentType\":\"increase\",\"idempotencyKey\":\"perf-${i}\",\"reason\":\"perf smoke\"}" \
    || { echo "write ${i} failed" >&2; exit 1; }
  END=$(date +%s%N)
  echo $(( (END - START) / 1000000 )) >> "$TMP/write.ms"
  START=$(date +%s%N)
  curl -s -o /dev/null -m 10 "$BASE?seedLotDbId=lot.perf&pageSize=10" \
    -H 'x-tenant-id: tenant.00' -H 'x-actor-id: actor.1' \
    || { echo "read ${i} failed" >&2; exit 1; }
  END=$(date +%s%N)
  echo $(( (END - START) / 1000000 )) >> "$TMP/read.ms"
done

percentile() {
  sort -n "$1" | awk -v p="$2" 'BEGIN{i=0} {v[NR]=$1} END{
    if (NR==0) {print "n/a"; exit}
    idx=int((NR-1)*p/100)+1; print v[idx]}'
}

echo "---"
echo "writes: n=$(wc -l < "$TMP/write.ms") p50=$(percentile "$TMP/write.ms" 50)ms p95=$(percentile "$TMP/write.ms" 95)ms p99=$(percentile "$TMP/write.ms" 99)ms"
echo "reads:  n=$(wc -l < "$TMP/read.ms")  p50=$(percentile "$TMP/read.ms" 50)ms  p95=$(percentile "$TMP/read.ms" 95)ms  p99=$(percentile "$TMP/read.ms" 99)ms"
P95W=$(percentile "$TMP/write.ms" 95)
echo "---"
if [ "$P95W" != "n/a" ] && [ "$P95W" -le 300 ]; then
  echo "PASS: write p95 ${P95W}ms within provisional bar (< 300 ms)"
else
  echo "FAIL: write p95 ${P95W}ms above provisional bar"
  exit 1
fi
