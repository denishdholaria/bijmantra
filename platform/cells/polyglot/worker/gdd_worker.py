"""Thermal-time GDD worker for the polyglot reference cell.

Contract `python-worker-gdd-1`: read one JSON job on stdin, write one JSON
result on stdout, exit 0. Any other exit code is a worker crash. The worker
receives scoped inputs only — no database URLs, no credentials, no broker
addresses — and must not need any: it is pure arithmetic over the given days.

Input:  {"method": "gdd-delegated", "base_temp_milli": int,
         "upper_cap_milli": int | null,
         "daily": [{"tmax_milli": int, "tmin_milli": int}, ...]}
Output: {"total_gdd_milli": int, "days_total": int, "days_positive": int,
         "computed_at_secs": int, "uncertainty_milli": null}

Behavioral modes for contract testing, selected by the
`BIJ_WORKER_MODE` environment variable (unset = normal):
- "crash": exit 3 immediately (worker crash).
- "slow": sleep 30s before computing (timeout kill expected).
- "stale": report computed_at_secs 3600s in the past (freshness rejection).
- "mismatch": add 1 to the total (recompute-mismatch rejection).
- "env": print the process environment as JSON and exit 0 (isolation probe;
  the Rust side never commits this output, it only inspects it in tests).
"""

import json
import os
import sys
import time

CORN_TMAX_CAP_MILLI = 30_000
CORN_TMIN_FLOOR_MILLI = 10_000


def gdd_mcmaster_wilhelm(base_temp_milli, upper_cap_milli, days):
    total = 0
    positive = 0
    for day in days:
        tmax = day["tmax_milli"]
        if upper_cap_milli is not None:
            tmax = min(tmax, upper_cap_milli)
        # Integer division truncates toward zero in Python for
        # non-negative operands, matching the Rust kernel's frozen
        # semantics over the validated (non-negative) range.
        mean = (tmax + day["tmin_milli"]) // 2
        daily = max(0, mean - base_temp_milli)
        total += daily
        if daily > 0:
            positive += 1
    return total, positive


def gdd_corn_specific(base_temp_milli, days):
    total = 0
    positive = 0
    for day in days:
        tmax = min(day["tmax_milli"], CORN_TMAX_CAP_MILLI)
        tmin = max(day["tmin_milli"], CORN_TMIN_FLOOR_MILLI)
        mean = (tmax + tmin) // 2
        daily = max(0, mean - base_temp_milli)
        total += daily
        if daily > 0:
            positive += 1
    return total, positive


def main():
    mode = os.environ.get("BIJ_WORKER_MODE", "")
    if mode == "crash":
        sys.exit(3)
    if mode == "env":
        json.dump({"env": dict(os.environ)}, sys.stdout)
        return
    if mode == "slow":
        time.sleep(30)

    job = json.load(sys.stdin)
    if job.get("method") != "gdd-delegated":
        sys.exit(4)
    base = job["base_temp_milli"]
    days = job["daily"]
    if job.get("corn_specific"):
        total, positive = gdd_corn_specific(base, days)
    else:
        total, positive = gdd_mcmaster_wilhelm(base, job.get("upper_cap_milli"), days)

    computed_at = int(time.time())
    if mode == "stale":
        computed_at -= 3600
    if mode == "mismatch":
        total += 1

    json.dump(
        {
            "total_gdd_milli": total,
            "days_total": len(days),
            "days_positive": positive,
            "computed_at_secs": computed_at,
            "uncertainty_milli": None,
        },
        sys.stdout,
    )


if __name__ == "__main__":
    main()
