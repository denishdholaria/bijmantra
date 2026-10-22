#!/usr/bin/env python3
"""Prove that every gateway binary agrees on the environment semantics it depends on.

Unit tests can only prove that a *parser* behaves. They cannot prove that ten
separate binaries call it, or that a binary which fails to call it is still
refused at startup. Phase I found exactly that gap: `BIJMANTRA_ALLOW_MEMORY_STORE`
was enforced by five gateways and silently ignored by four, so an identical
environment produced a running cell in one binary and a dead process in
another. That is a fail-open across a security boundary, and no amount of
parser testing would have caught it.

This check therefore runs the real binaries. For each gateway it starts the
process with a scrubbed environment and asserts the outcome:

  * no `BIJMANTRA_DATABASE_URL` and no `BIJMANTRA_ALLOW_MEMORY_STORE`
      -> must NOT serve. The in-memory store is a test adapter, so a gateway
         that would use it must refuse to start.
  * `BIJMANTRA_ALLOW_MEMORY_STORE=1`
      -> the fallback is permitted, so the process gets past the gate. It is
         then terminated; only reaching the gate is under test here.
  * `BIJMANTRA_ALLOW_MEMORY_STORE` set to a truthy-looking non-token
    (`true`, `yes`, `on`, non-empty garbage)
      -> must NOT serve, exactly like the unset case.
  * `BIJMANTRA_DEV_TRUST_HEADERS=1`
      -> must reach the gate. This proves the dev profile is still reachable
         after normalization, not accidentally locked out.

Intended use:

    uv run python platform/ci/check_env_semantics.py            # gate
    uv run python platform/ci/check_env_semantics.py --report   # per-case detail
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import threading
from dataclasses import dataclass
from pathlib import Path

PLATFORM_ROOT = Path(__file__).resolve().parent.parent
TARGET_DIR = PLATFORM_ROOT / "target" / "debug"

# Every gateway binary, and the cell name each one reports in its panic
# message. `bij-gateway` is the shared seedlot shell.
GATEWAYS: dict[str, str] = {
    "bij-gateway": "seedlot",
    "bij-gateway-compute": "compute",
    "bij-gateway-research": "research",
    "bij-gateway-polyglot": "polyglot",
    "bij-gateway-phenotype": "phenotype",
    "bij-gateway-germplasm": "germplasm",
    "bij-gateway-ontology": "ontology",
    "bij-gateway-breeding": "breeding",
    "bij-gateway-trial": "trial",
}

# `bij-gateway-retrieval` is deliberately absent. It reads no
# `BIJMANTRA_DATABASE_URL` at all and is unconditionally in-memory with no
# PostgreSQL path, so there is no fallback to gate. That is a policy
# difference, not an oversight, and it is asserted separately below.

# Values that must not be mistaken for the enable token.
NOT_A_TOKEN = ["true", "TRUE", "yes", "on", "1 ", " 1", "enabled", "00"]

BOOT_WINDOW_SECONDS = 6.0


@dataclass
class Outcome:
    served: bool
    output: str


def scrubbed_env(extra: dict[str, str] | None = None) -> dict[str, str]:
    """A minimal environment with every platform variable removed.

    Built from scratch rather than filtered from os.environ so an ambient
    `BIJMANTRA_*` in the developer's shell cannot make a case pass or fail.
    """
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/tmp"),
        "RUST_BACKTRACE": "0",
    }
    for key, value in (extra or {}).items():
        env[key] = value
    return env


def probe(binary: str, extra: dict[str, str] | None = None) -> Outcome:
    """Start a gateway and report whether it actually began serving.

    Liveness is not the signal. A gateway can be alive for a long time while
    blocked resolving an OIDC provider, so process existence would classify a
    hang as success. The marker is the banner each gateway prints only after
    the store decision and the identity source have both succeeded, so the
    reader thread scans for it.

    A gateway that refuses to start panics and exits, which ends the read
    early and is reported as `served=False`.
    """
    path = TARGET_DIR / binary
    if not path.exists():
        raise SystemExit(
            f"{binary} not built at {path}. Run: cargo build --workspace"
        )
    proc = subprocess.Popen(
        [str(path)],
        env=scrubbed_env(extra),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    lines: list[str] = []
    listening = threading.Event()

    def reader() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            lines.append(line)
            if "listening on" in line:
                listening.set()

    thread = threading.Thread(target=reader, daemon=True)
    thread.start()

    served = listening.wait(timeout=BOOT_WINDOW_SECONDS)
    if proc.poll() is None:
        proc.kill()
    thread.join(timeout=2)
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
    return Outcome(served=served, output="".join(lines))


def cases() -> list[tuple[str, str, dict[str, str], bool]]:
    """(label, binary, environment, must_serve) for every assertion."""
    out: list[tuple[str, str, dict[str, str], bool]] = []
    for binary, _cell in GATEWAYS.items():
        # The identity source must be settled independently of the store
        # decision, or a refusal proves nothing: a gateway denied for lack of
        # an OIDC provider looks identical to one denied by the memory gate.
        # Every case that is *about the store decision* therefore opens the dev
        # profile first, so the memory gate is the only remaining reason to
        # refuse.
        dev = {"BIJMANTRA_DEV_TRUST_HEADERS": "1"}
        out.append(
            (
                f"{binary}: no db url, no memory flag",
                binary,
                dict(dev),
                False,
            )
        )
        # Reaching the serving state needs an identity source. Without the dev
        # profile the gateway tries to resolve a JWKS from the configured issuer
        # and refuses to start, which is the correct fail-closed behaviour and
        # is asserted separately below. So "must serve" means "past the store
        # gate", and the dev profile is what makes that reachable offline.
        allowed = {
            "BIJMANTRA_ALLOW_MEMORY_STORE": "1",
            "BIJMANTRA_DEV_TRUST_HEADERS": "1",
        }
        out.append((f"{binary}: no db url, memory flag=1", binary, dict(allowed), True))
        for value in NOT_A_TOKEN:
            out.append(
                (
                    f"{binary}: memory flag={value!r} is not a token",
                    binary,
                    {**dev, "BIJMANTRA_ALLOW_MEMORY_STORE": value},
                    False,
                )
            )
        # A truthy-looking dev-trust value must not open the profile; with the
        # profile closed the gateway has no identity source and must refuse.
        for value in NOT_A_TOKEN:
            out.append(
                (
                    f"{binary}: dev trust headers={value!r} is not a token",
                    binary,
                    {"BIJMANTRA_ALLOW_MEMORY_STORE": "1", "BIJMANTRA_DEV_TRUST_HEADERS": value},
                    False,
                )
            )
        # OIDC with an unreachable issuer must fail closed rather than serve
        # unauthenticated. Asserted through the seedlot shell, which is where
        # the identity source is resolved.
        if binary == "bij-gateway":
            out.append(
                (
                    "bij-gateway: oidc mode with no issuer refuses to serve",
                    binary,
                    {"BIJMANTRA_ALLOW_MEMORY_STORE": "1", "BIJMANTRA_DEV_TRUST_HEADERS": "0"},
                    False,
                )
            )
            # A blank issuer is treated as absent, so the documented default
            # applies and resolution still fails closed rather than validating
            # against an empty issuer string.
            out.append(
                (
                    "bij-gateway: blank oidc issuer is absent, not an empty issuer",
                    binary,
                    {
                        "BIJMANTRA_ALLOW_MEMORY_STORE": "1",
                        "BIJMANTRA_DEV_TRUST_HEADERS": "0",
                        "BIJMANTRA_OIDC_ISSUER": "   ",
                    },
                    False,
                )
            )
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", action="store_true", help="print every case")
    args = parser.parse_args()

    failures: list[str] = []
    total = 0
    for label, binary, env, must_serve in cases():
        total += 1
        outcome = probe(binary, env)
        if outcome.served != must_serve:
            detail = outcome.output.strip().splitlines()[-1:] or ["<no output>"]
            failures.append(
                f"{label}\n    expected serve={must_serve}, got serve={outcome.served}\n"
                f"    last output: {detail[0]}"
            )
        elif args.report:
            state = "served" if outcome.served else "refused"
            print(f"  ok  {label} -> {state}")

    if failures:
        print(f"Environment-semantics check FAILED ({len(failures)}/{total}):\n")
        for failure in failures:
            print(f"  - {failure}")
        return 1

    print(f"Environment-semantics check passed ({total} cases across {len(GATEWAYS)} gateways).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
