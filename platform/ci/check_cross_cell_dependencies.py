#!/usr/bin/env python3
"""Enforce the one-cell-writes-its-own-data invariant as a graph property.

The platform's architecture states it in `agent.config.yaml`:

    a cell owns its operational database boundary; no cross-cell table access
    or shared write authority

and in `.github/docs/architecture/CURRENT.md`, which records the seedlot cell
as "one-writer inventory adjustment ledger". Stated in prose, that invariant is
only as strong as the next person's memory. This check makes it a property of
the workspace that a build fails on.

## Why this is not a clippy lint

`disallowed-methods` in `platform/clippy.toml` catches an illegal *call site*:
a cell that tries to open a pool, read the host clock, or spawn a process
without going through the owning boundary. It cannot express a dependency-graph
property, because "which crates does this crate reach" is not something clippy
knows. A cell that never calls anything suspicious can still hold another
cell's types in a field and read its schema through them.

The other architectural ratchets in this directory work the same way: they read
files and count patterns. This one reads the resolved dependency graph instead.

## What it checks

For every `bij-cell-*` member of the workspace, the transitive closure of its
normal and build dependencies must contain no other `bij-cell-*` crate.

Dev dependencies are excluded. A test that exercises two cells together is
legitimate evidence, and a *test-only* edge would otherwise force the
production invariant to be weakened to accommodate it. That distinction is the
same one `test-subprocess-spawn` draws for container-driving tests, recorded in
the 2026-09-27 phase-g re-baseline note.

Shared infrastructure is explicitly permitted, because a cell is expected to
depend on it: `bij-kernel` for identity, tenancy, policy and the denial type;
`bij-db` for PostgreSQL mechanics; `bij-egress` for outbound transport;
`bij-sandbox` for process authority. The invariant is about cells, not about
the workspace being hermetic.

Intended use:

    uv run python platform/ci/check_cross_cell_dependencies.py
    uv run python platform/ci/check_cross_cell_dependencies.py --report
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

CI_DIR = Path(__file__).resolve().parent
PLATFORM_ROOT = CI_DIR.parent
MANIFEST = PLATFORM_ROOT / "Cargo.toml"

# Crates a cell is expected to depend on. Each is a boundary, not a data owner:
# they hold no cell's records and grant no write authority over another cell's
# schema.
ALLOWED_CELL_DEPENDENCIES = {
    "bij-kernel",
    "bij-db",
    "bij-egress",
    "bij-sandbox",
}

CELL_CRATE_PREFIX = "bij-cell-"


def workspace_members() -> list[str]:
    """Return the workspace member list, parsed from the manifest."""
    manifest = MANIFEST.read_text(encoding="utf-8")
    match = re.search(r"^members\s*=\s*\[(.*?)\]", manifest, re.S | re.M)
    if match is None:
        raise SystemExit(f"cannot read [workspace] members from {MANIFEST}")
    return re.findall(r'"([^"]+)"', match.group(1))


def cell_crates(members: list[str]) -> list[str]:
    """Return the cell crate names in the workspace, deterministically ordered."""
    found = []
    for member in members:
        manifest = PLATFORM_ROOT / member / "Cargo.toml"
        if not manifest.exists():
            raise SystemExit(f"workspace member has no manifest: {member}")
        text = manifest.read_text(encoding="utf-8")
        name = re.search(r'^name\s*=\s*"([^"]+)"', text, re.M)
        if name is None:
            raise SystemExit(f"cannot read package name from {manifest}")
        if name.group(1).startswith(CELL_CRATE_PREFIX):
            found.append(name.group(1))
    return sorted(found)


def cell_dependencies(crate: str) -> set[str]:
    """Return the transitive closure of a crate's internal normal/build deps.

    `cargo tree` is the resolver, so this reflects the graph that actually
    builds rather than a hand-maintained list that can drift from it. Dev
    dependencies are excluded via `--edges`.
    """
    result = subprocess.run(
        [
            "cargo",
            "tree",
            "-p",
            crate,
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--manifest-path",
            str(MANIFEST),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise SystemExit(
            f"cargo tree failed for {crate}; the workspace does not resolve.\n"
            f"{result.stderr.strip()}"
        )
    found = set()
    for line in result.stdout.splitlines():
        name = line.split(" ")[0].strip()
        if name.startswith("bij-"):
            found.add(name)
    return found


def evaluate() -> tuple[list[str], list[str]]:
    """Return (violations, notes) for the current tree."""
    members = workspace_members()
    cells = cell_crates(members)
    violations: list[str] = []
    notes: list[str] = []

    for cell in cells:
        dependencies = cell_dependencies(cell)
        foreign = sorted(
            dependency
            for dependency in dependencies
            if dependency.startswith(CELL_CRATE_PREFIX) and dependency != cell
        )
        if foreign:
            violations.append(
                f"{cell} depends on another cell: {', '.join(foreign)}"
            )

        unexpected = sorted(
            dependency
            for dependency in dependencies
            if not dependency.startswith(CELL_CRATE_PREFIX)
            and dependency != cell
            and dependency not in ALLOWED_CELL_DEPENDENCIES
        )
        if unexpected:
            notes.append(
                f"{cell} depends on {', '.join(unexpected)}, which is not in "
                f"ALLOWED_CELL_DEPENDENCIES. If that is intentional, add it "
                f"there with a reason."
            )

    return violations, notes


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--report",
        action="store_true",
        help="print each cell's internal dependency closure without gating",
    )
    args = parser.parse_args()

    cells = cell_crates(workspace_members())

    if args.report:
        print(f"{len(cells)} cell type(s) in the workspace\n")
        for cell in cells:
            dependencies = sorted(
                dependency for dependency in cell_dependencies(cell) if dependency != cell
            )
            print(f"{cell}")
            for dependency in dependencies:
                print(f"    {dependency}")
        return 0

    violations, notes = evaluate()

    for note in notes:
        print(f"note: {note}")

    if violations:
        print("\nCross-cell dependency check failed:")
        for violation in violations:
            print(f"- {violation}")
        print()
        print("A cell owns its operational database boundary. Two cells")
        print("reaching each other is either a shared-table access, a shared")
        print("write authority, or a synchronous dependency on a critical write")
        print("path. The fix is an explicit cross-cell contract, a versioned")
        print("event, or a query against the owning cell's boundary -- not a")
        print("second dependency edge.")
        return 1

    print(
        f"Cross-cell dependency check passed "
        f"({len(cells)} cell type(s), no cell reaches another)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
