#!/usr/bin/env python3
"""Ratchet the platform's architectural invariants so they cannot silently regress.

Each rule below defends a rule that is written down in the architecture
documentation or the agent operating instructions. None of them are cosmetic.

The check is a *ratchet*, not a threshold. The committed baseline records the
exact number of offending lines per file at the point the rule was adopted. The
check fails when a file gains occurrences, or when a file that had none starts
emitting them. It does not fail when a file improves, and it prints the
improvement so progress stays visible. That asymmetry is deliberate: it lets
the baseline shrink slice by slice without blocking unrelated work, while any
new violation is a hard failure.

Intended use:

    uv run python platform/ci/check_architecture_ratchets.py            # gate
    uv run python platform/ci/check_architecture_ratchets.py --report   # counts
    uv run python platform/ci/check_architecture_ratchets.py --update   # re-baseline

Re-baselining is a reviewed change. The diff is the evidence that a violation
was accepted rather than introduced.
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

CI_DIR = Path(__file__).resolve().parent
PLATFORM_ROOT = CI_DIR.parent
BASELINE_PATH = CI_DIR / "baselines" / "architecture.json"

SKIPPED_PARTS = {"target"}


def platform_sources(scope: str) -> list[Path]:
    """Return the Rust sources a rule scope selects, deterministically ordered."""
    root = PLATFORM_ROOT
    if scope == "src":
        paths = root.glob("**/src/**/*.rs")
    elif scope == "src-all-except-sandbox":
        # Production sources, minus the crate allowed to own subprocess
        # authority.
        #
        # Deliberately narrower than exempting the whole crate's presence:
        # every other crate's production sources stay in scope, so a cell that
        # built its own process would fail the gate.
        paths = (p for p in root.glob("**/src/**/*.rs") if "sandbox/src" not in p.as_posix())
    elif scope == "test-sources":
        # Integration test trees only. A test that intentionally drives a
        # container runtime has a different authority model from a production
        # worker, and counting it as production would either force it through
        # the worker sandbox or force the worker invariant to be weakened.
        paths = root.glob("**/tests/**/*.rs")
    elif scope == "all":
        paths = root.glob("**/*.rs")
    elif scope == "all-except-bij-db":
        # Everything except the crate that is allowed to own these mechanisms.
        paths = (p for p in root.glob("**/*.rs") if "db/src" not in p.as_posix())
    elif scope == "all-except-egress":
        # Everything except the crate that is allowed to own network authority.
        #
        # The egress boundary is the one place permitted to construct an HTTP
        # client, because constructing one is how outbound authority is
        # acquired. The exemption is the whole crate rather than a single file:
        # the boundary has to build the client it pins, and splitting that
        # across a helper would only hide the acquisition.
        approved = "egress/src"
        paths = (p for p in root.glob("**/*.rs") if approved not in p.as_posix())
    elif scope == "all-except-clock-adapter":
        # Everything except the single approved wall-clock adapter module.
        #
        # Deliberately narrower than exempting the whole kernel crate: the
        # kernel is where a hidden clock read in the admission gate would be
        # most damaging, so every other kernel module stays in scope.
        approved = "kernel/src/clock.rs"
        paths = (p for p in root.glob("**/*.rs") if not p.as_posix().endswith(approved))
    else:
        raise ValueError(f"unknown scope: {scope}")
    return sorted(
        path
        for path in paths
        if not SKIPPED_PARTS.intersection(path.relative_to(root).parts)
    )


class Rule:
    """One architectural invariant, expressed as a per-file occurrence ratchet.

    `pattern` matches a single offending line. `scope` selects which sources
    are examined. `rationale` records why the platform cares, so a future
    reader can tell whether the rule still applies.
    """

    def __init__(
        self,
        rule_id: str,
        title: str,
        pattern: re.Pattern[str],
        scope: str,
        rationale: str,
    ) -> None:
        self.rule_id = rule_id
        self.title = title
        self.pattern = pattern
        self.scope = scope
        self.rationale = rationale

    def count(self) -> dict[str, int]:
        """Return offending-line counts keyed by repo-relative POSIX path."""
        found: dict[str, int] = {}
        for path in platform_sources(self.scope):
            relative = path.relative_to(PLATFORM_ROOT).as_posix()
            try:
                lines = path.read_text(encoding="utf-8").splitlines()
            except UnicodeDecodeError:
                continue
            hits = sum(1 for line in lines if self.pattern.search(line))
            if hits:
                found[relative] = hits
        return found


RULES: list[Rule] = [
    Rule(
        rule_id="wall-clock-in-platform",
        title="Direct wall-clock reads are confined to approved adapter locations",
        pattern=re.compile(r"\bSystemTime::now\b"),
        scope="all-except-clock-adapter",
        rationale=(
            "Reproducibility invariant: deterministic logic must not read the wall "
            "clock implicitly. The single approved adapter is "
            "kernel/src/clock.rs, which is excluded; every other module, "
            "including the rest of the kernel, stays in scope so a hidden clock "
            "read in the admission gate cannot hide there. Lease, autonomy-window "
            "and replay-sensitive paths must receive time explicitly through "
            "RequestContext, not by sampling the host. Monotonic Instant reads "
            "measure elapsed duration and are not wall-clock reads."
        ),
    ),
    Rule(
        rule_id="outbound-http-client-construction",
        title="Outbound HTTP clients are constructed only inside the approved egress boundary",
        pattern=re.compile(r"\breqwest::Client(?:Builder)?::(?:new|builder)\b"),
        scope="all-except-egress",
        rationale=(
            "No-ambient-authority invariant: a cell must not obtain network reach "
            "by constructing its own client. Destination policy, DNS validation and "
            "address pinning belong to one egress boundary, not to each client. "
            "platform/egress is the approved owner and is exempt; every other crate, "
            "including the gateway shell and the retrieval cell, must acquire "
            "transport from it instead."
        ),
    ),
    Rule(
        rule_id="subprocess-spawn",
        title="Production subprocess spawning is confined to the approved sandbox boundary",
        pattern=re.compile(r"\b(?:std::process|tokio::process|process)::Command::new\b"),
        scope="src-all-except-sandbox",
        rationale=(
            "Failure-isolation invariant: spawning a process is granting ambient "
            "authority. Every production spawn must sit behind an explicit sandbox "
            "policy that states executable, environment, filesystem, network, "
            "resource and privilege authority. platform/sandbox is the approved "
            "owner and is exempt; every other crate's production sources stay in "
            "scope, so a cell cannot obtain process authority by constructing a "
            "Command itself."
        ),
    ),
    Rule(
        rule_id="test-subprocess-spawn",
        title="Test infrastructure subprocess sites are counted separately from production",
        pattern=re.compile(r"\b(?:std::process|tokio::process|process)::Command::new\b"),
        scope="test-sources",
        rationale=(
            "A test that intentionally drives a container runtime, or a test helper "
            "that inspects process state, has a different authority model from a "
            "production worker and is not the thing the worker invariant protects. "
            "Counting it as production would either force it through the worker "
            "sandbox, which is the wrong shape, or force the production invariant to "
            "be weakened to accommodate it. It is counted here instead, so the "
            "distinction stays visible rather than being erased."
        ),
    ),
    Rule(
        rule_id="postgres-mechanics-owned-by-bij-db",
        title="Shared PostgreSQL mechanics are defined once, in bij-db",
        pattern=re.compile(
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?"
            r"(?:fn|enum)\s+"
            r"(?:map_db_error|is_unique_violation|set_tenant|finish_tx"
            r"|escape_like|CommitOutcome)\b"
        ),
        scope="all-except-bij-db",
        rationale=(
            "Ownership invariant: the mechanical parts of talking to PostgreSQL "
            "have exactly one owner. A cell may call bij_db for pool sizing, "
            "error classification, tenant session context, commit outcome and "
            "migration execution, but it may not define its own. Nine copies of "
            "each were removed when bij-db was created; this rule keeps them from "
            "returning one at a time. It counts definitions, not call sites, so "
            "migrating a caller never needs a baseline change."
        ),
    ),
    Rule(
        rule_id="stdout-print-in-platform",
        title="Platform infrastructure emits structured telemetry, not ad-hoc stdout",
        pattern=re.compile(r"^\s*(?!//).*?\be?println!\s*\("),
        scope="src",
        rationale=(
            "Observability invariant: gateway and cell code must publish structured "
            "events with request, tenant, cell and outcome fields. Ad-hoc printing "
            "cannot be queried, cannot be redacted, and cannot be correlated."
        ),
    ),
]


def load_baseline() -> dict[str, dict[str, int]]:
    if not BASELINE_PATH.exists():
        return {}
    data = json.loads(BASELINE_PATH.read_text(encoding="utf-8"))
    return {rule_id: dict(counts) for rule_id, counts in data.get("rules", {}).items()}


def build_baseline(notes: dict[str, str] | None = None) -> dict[str, object]:
    baseline: dict[str, object] = {
        "schema": 1,
        "description": (
            "Recorded per-file occurrence counts for each architectural ratchet. "
            "The gate fails on growth; decreases are progress and are reported."
        ),
        "rules": {rule.rule_id: rule.count() for rule in RULES},
    }
    # Re-baselining must not destroy the recorded rationale for earlier
    # decisions. A note is the only record of *why* a count was accepted, so
    # dropping it on every --update would quietly erase the audit trail.
    if notes:
        baseline["rebaseline_notes"] = notes
    return baseline


def load_notes() -> dict[str, str]:
    if not BASELINE_PATH.exists():
        return {}
    data = json.loads(BASELINE_PATH.read_text(encoding="utf-8"))
    return dict(data.get("rebaseline_notes", {}))


def evaluate(baseline: dict[str, dict[str, int]]) -> tuple[list[str], list[str]]:
    """Return (regressions, improvements) for the current tree."""
    regressions: list[str] = []
    improvements: list[str] = []

    for rule in RULES:
        current = rule.count()
        recorded = baseline.get(rule.rule_id, {})

        for path, count in sorted(current.items()):
            allowed = recorded.get(path, 0)
            if count > allowed:
                regressions.append(
                    f"{rule.rule_id}: {path} has {count} occurrence(s), "
                    f"baseline allows {allowed}"
                )
            elif count < allowed:
                improvements.append(
                    f"{rule.rule_id}: {path} {allowed} -> {count} "
                    f"(re-baseline with --update)"
                )

        for path, allowed in sorted(recorded.items()):
            if path not in current:
                improvements.append(
                    f"{rule.rule_id}: {path} {allowed} -> 0 (re-baseline with --update)"
                )

    return regressions, improvements


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument(
        "--update",
        action="store_true",
        help="rewrite the baseline from the current tree (reviewed change)",
    )
    group.add_argument(
        "--report",
        action="store_true",
        help="print current counts per rule without gating",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()

    if args.update:
        BASELINE_PATH.parent.mkdir(parents=True, exist_ok=True)
        BASELINE_PATH.write_text(
            json.dumps(build_baseline(load_notes()), indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        print(f"Rewrote {BASELINE_PATH.relative_to(PLATFORM_ROOT.parent)}.")
        return 0

    baseline = load_baseline()

    if args.report:
        for rule in RULES:
            counts = rule.count()
            total = sum(counts.values())
            print(f"{rule.rule_id}: {total} occurrence(s) in {len(counts)} file(s)")
            for path, count in sorted(counts.items()):
                print(f"    {count:3d}  {path}")
        return 0

    regressions, improvements = evaluate(baseline)

    for note in improvements:
        print(f"improved: {note}")

    if regressions:
        print("Platform architecture ratchet failed:")
        for issue in regressions:
            print(f"- {issue}")
        print()
        print("Each rule defends a documented architectural invariant. Fix the")
        print("violation, or record a reviewed decision and re-baseline with --update.")
        return 1

    print("Platform architecture ratchet passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
