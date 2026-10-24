"""Thin client for the scientific-compute cell's ``reml-ai`` and ``blup-mme``
methods.

Purpose: submit Average-Information REML variance-component estimation and
Henderson MME breeding-value prediction to the authoritative numerical
boundary (``platform/cells/compute``) over the existing scientific job
contract (``POST /api/v2/compute/jobs``). The breeding-value service owns
observation retrieval and domain preparation; this module owns only
contract encoding, deterministic intent identity, and response/error
mapping. It performs no science: no variance math, no fallbacks, no
default heritability, no local solves.

Non-responsibilities: observation queries/joins (the service), the REML
and BLUP numerics themselves (the cell), and any other compute-cell
method.
"""

from __future__ import annotations

import hashlib
import json
import logging
import math
from dataclasses import dataclass

import httpx


logger = logging.getLogger(__name__)

#: Method identifier in the cell's ScientificMethod vocabulary.
METHOD = "reml-ai"
#: Kernel version the cell records for this method. Asserted against every
#: job response so contract drift fails closed instead of silently changing
#: the estimator under the caller.
KERNEL_VERSION = "reml-1"

#: Observation budget mirrored from the cell contract
#: (``MAX_REML_OBSERVATIONS``). Checked here to fail fast without a wasted
#: submit; the cell remains the enforcing authority.
MAX_REML_OBSERVATIONS = 1000
#: Random-effect group budget mirrored from the cell contract
#: (``MAX_REML_GROUPS``). Bounds the q x q relationship matrix on the wire.
MAX_REML_GROUPS = 200

#: Convergence tolerance default: the kernel default in log-variance score
#: units. Passed explicitly so the job records what it ran under.
DEFAULT_TOLERANCE = 1e-8
#: Iteration default: the kernel default. Each iteration is a dense O(n^3)
#: solve; the cell caps the ceiling.
DEFAULT_MAX_ITERATIONS = 100


class ComputeCellError(Exception):
    """Base error for compute-cell job invocation."""


class ComputeCellTransportError(ComputeCellError):
    """The cell could not be reached or answered outside the job contract."""


class ComputeCellRejectedError(ComputeCellError):
    """The cell refused the submission (stable denial code, e.g. a
    non-convergent estimation, a singular model, or invalid inputs).
    Never retried with defaults: a rejection is an answer, not a missing
    value."""

    def __init__(self, status: int, code: str, message: str) -> None:
        super().__init__(f"compute cell rejected (HTTP {status}, {code}): {message}")
        self.status = status
        self.code = code
        self.message = message


# Historical names from the reml-ai-only slice; kept as aliases so existing
# callers and tests keep working. New code uses the ComputeCell* names.
RemlCellError = ComputeCellError
RemlCellTransportError = ComputeCellTransportError
RemlCellRejectedError = ComputeCellRejectedError


@dataclass(frozen=True)
class RemlEstimate:
    """A stored cell estimate. ``heritability`` is the cell's own
    varA / (varA + varE) result, consumed as returned — never recomputed
    or defaulted here. A KKT-certified boundary optimum arrives as
    ``var_a == 0.0`` with ``boundary_solution`` true (never a clipped
    negative); interior estimates carry it false."""

    var_a: float
    var_e: float
    heritability: float
    iterations: int
    converged: bool
    boundary_solution: bool
    boundary_kkt_score: float
    code: str
    kernel_version: str
    inputs_digest: str
    replayed: bool
    #: Cell-issued public identity of the stored job. Carried so a
    #: downstream BLUP job can link its scientific lineage to this REML
    #: job through the existing source-refs convention.
    public_id: str


#: Method identifier for Henderson MME breeding-value prediction.
BLUP_METHOD = "blup-mme"
#: Kernel version the cell records for this method (one version per owning
#: kernel module, shared with gblup).
BLUP_KERNEL_VERSION = "blup-1"

#: Observation budget mirrored from the cell contract
#: (``MAX_BLUP_OBSERVATIONS``); the cell remains the enforcing authority.
MAX_BLUP_OBSERVATIONS = 1000
#: Fixed/random-effect dimension budget mirrored from the cell contract
#: (``MAX_BLUP_GROUPS``).
MAX_BLUP_GROUPS = 200


@dataclass(frozen=True)
class BlupEstimate:
    """A stored cell BLUP/MME solution. ``breeding_values[j]`` belongs to
    random-effect column j (identifier binding stays with the submitting
    service, which owns ordering); ``beta`` carries the fixed effects.
    ``pev[j]`` is the prediction-error variance of ``breeding_values[j]``
    from the actual MME coefficient system (fixed-effect uncertainty
    included); ``reliability[j]`` is the model-based reliability
    ``1 - PEV/(varA * A_ii)``, or None when undefined. A certified
    boundary optimum (``var_a == 0.0`` upstream) arrives with exact-zero
    breeding values and ``boundary_solution`` true — the closed-form
    u = 0, never a solver artifact — with exactly-zero PEV, null
    reliability, and status ``UNDEFINED_ZERO_GENETIC_VARIANCE``."""

    beta: list[float]
    breeding_values: list[float]
    pev: list[float]
    reliability: list[float | None]
    reliability_status: str
    boundary_solution: bool
    code: str
    kernel_version: str
    inputs_digest: str
    replayed: bool
    public_id: str


def _require_finite_vector(values: list[float], name: str) -> None:
    for value in values:
        if (
            isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(value)
        ):
            raise RemlCellError(f"reml-ai {name} must be finite (got {value!r})")


def _require_source_refs(refs: list[str] | None) -> list[str]:
    """Validate lineage source refs (opaque cell-issued public ids).

    The cell re-validates shape at admission; this fails fast on blank or
    non-string entries so a broken lineage link never submits. An empty
    list is legitimate (e.g. the explicit no-pedigree REML path, which
    carries no upstream relationship job).
    """
    if refs is None:
        return []
    checked: list[str] = []
    for ref in refs:
        if not isinstance(ref, str) or not ref.strip():
            raise RemlCellError(f"invalid lineage source ref: {ref!r}")
        checked.append(ref.strip())
    return checked


def build_reml_inputs(
    y: list[float],
    x_rows: list[list[float]],
    z_rows: list[list[float]],
    a_rows: list[list[float]],
) -> dict:
    """Encode observation-derived data as ``reml-ai`` method inputs.

    Args:
        y: phenotype vector (length n). None values must already be
            excluded by the caller; non-finite values fail closed here.
        x_rows: fixed-effects design rows (n x p, row-major).
        z_rows: random-effects design rows (n x q, row-major).
        a_rows: relationship matrix rows (q x q, row-major) — the
            canonical ``A`` shipped by the authoritative
            ``pedigree-relationship`` job over the same group order as
            the ``Z`` columns, or the explicit identity for the marked
            ``NO_PEDIGREE_AVAILABLE`` policy. The matrix is carried by
            value (never recomputed here): its entries enter the REML
            inputs digest, so changing the pedigree always yields a new
            scientific identity and can never replay an unrelated-
            individual result.

    Row i of y, X, and Z must describe the same observation; ordering is
    the caller's responsibility and is preserved verbatim. This builder
    performs no science: no Henderson recursion, no matrix construction
    or inversion, no inbreeding calculation.
    """
    n = len(y)
    if n == 0:
        raise RemlCellError("reml-ai needs at least one observation")
    if n > MAX_REML_OBSERVATIONS:
        raise RemlCellError(
            f"reml-ai observation count {n} exceeds the cell budget ({MAX_REML_OBSERVATIONS})"
        )
    if len(x_rows) != n or len(z_rows) != n:
        raise RemlCellError("reml-ai design rows must match the observation count")
    _require_finite_vector([float(v) for v in y], "phenotypes")
    p = len(x_rows[0]) if x_rows else 0
    q = len(z_rows[0]) if z_rows else 0
    if p == 0 or q == 0:
        raise RemlCellError("reml-ai design matrices must have at least one column")
    if q > MAX_REML_GROUPS:
        raise RemlCellError(f"reml-ai group count {q} exceeds the cell budget ({MAX_REML_GROUPS})")
    if len(a_rows) != q or any(len(row) != q for row in a_rows):
        raise RemlCellError("reml-ai relationship matrix must be square over the groups")
    flat_x: list[float] = []
    for row in x_rows:
        if len(row) != p:
            raise RemlCellError("reml-ai fixed-effects rows are ragged")
        flat_x.extend(float(v) for v in row)
    flat_z: list[float] = []
    for row in z_rows:
        if len(row) != q:
            raise RemlCellError("reml-ai random-effects rows are ragged")
        flat_z.extend(float(v) for v in row)
    flat_a: list[float] = []
    for row in a_rows:
        flat_a.extend(float(v) for v in row)
    _require_finite_vector(flat_x, "fixed effects")
    _require_finite_vector(flat_z, "random effects")
    _require_finite_vector(flat_a, "relationship matrix")
    return {
        "kind": METHOD,
        "phenotypes": [float(v) for v in y],
        "fixedEffects": {"rows": n, "cols": p, "valuesRowMajor": flat_x},
        "randomEffects": {"rows": n, "cols": q, "valuesRowMajor": flat_z},
        "relationship": {"rows": q, "cols": q, "valuesRowMajor": flat_a},
    }


def intent_identity(method: str, inputs: dict) -> tuple[str, str]:
    """Deterministic (code, idempotency key) for one scientific intent.

    Same method + same inputs always yield the same identity, so a retry
    after transport failure replays the stored estimate instead of
    appending a duplicate job. New observation data means new inputs,
    hence a new job: estimate history is append-only.
    """
    canonical = json.dumps(inputs, sort_keys=True, separators=(",", ":"))
    digest = hashlib.sha256(f"{method}|{canonical}".encode()).hexdigest()
    return f"reml-{digest[:16]}", f"reml-cell-{digest[:24]}"


class RemlCellClient:
    """Submit ``reml-ai`` and ``blup-mme`` jobs to the compute gateway.

    The client is deliberately thin: explicit contract encoding per
    method, no estimation or solve logic. One transport and identity
    context serves both methods. Pass an ``httpx.AsyncClient`` (e.g.
    with a mock transport) in tests to avoid the network.
    """

    def __init__(
        self,
        base_url: str,
        tenant_id: str,
        actor_id: str,
        timeout_s: float = 120.0,
        authorization: str | None = None,
        http_client: httpx.AsyncClient | None = None,
    ) -> None:
        if not tenant_id or not actor_id:
            raise RemlCellError("reml-ai requires tenant and actor identity")
        self._base_url = base_url.rstrip("/")
        self._tenant_id = tenant_id
        self._actor_id = actor_id
        self._timeout_s = timeout_s
        self._authorization = authorization
        self._http_client = http_client

    def _headers(self) -> dict[str, str]:
        headers = {
            "accept": "application/json",
            "x-tenant-id": self._tenant_id,
            "x-actor-id": self._actor_id,
        }
        if self._authorization:
            headers["authorization"] = self._authorization
        return headers

    async def estimate(
        self,
        inputs: dict,
        *,
        assumptions: str,
        init_var_a: float,
        init_var_e: float,
        tolerance: float = DEFAULT_TOLERANCE,
        max_iterations: int = DEFAULT_MAX_ITERATIONS,
        source_refs: list[str] | None = None,
    ) -> RemlEstimate:
        """Run one ``reml-ai`` estimation through the cell job contract.

        Raises:
            RemlCellError: invalid caller-side arguments (empty
                assumptions, non-positive inits, bad controls).
            RemlCellRejectedError: the cell refused (invalid inputs,
                non-convergence, budgets). The caller must surface this,
                never replace it with a default estimate.
            RemlCellTransportError: unreachable cell or off-contract reply.
        """
        if not assumptions or not assumptions.strip():
            raise RemlCellError("reml-ai requires explicit model assumptions")
        for name, value in (
            ("init_var_a", init_var_a),
            ("init_var_e", init_var_e),
            ("tolerance", tolerance),
        ):
            if (
                isinstance(value, bool)
                or not isinstance(value, (int, float))
                or not math.isfinite(value)
                or value <= 0
            ):
                raise RemlCellError(f"reml-ai {name} must be finite and positive")
        if not isinstance(max_iterations, int) or max_iterations <= 0:
            raise RemlCellError("reml-ai max_iterations must be a positive integer")
        refs = _require_source_refs(source_refs)
        payload = dict(inputs)
        payload["initVarA"] = float(init_var_a)
        payload["initVarE"] = float(init_var_e)
        payload["tolerance"] = float(tolerance)
        payload["maxIterations"] = max_iterations
        code, key = intent_identity(METHOD, payload)
        body = {
            "code": code,
            "method": METHOD,
            "inputs": payload,
            "sourceRefs": refs,
            "assumptions": assumptions.strip(),
            "idempotencyKey": key,
        }
        owns_client = self._http_client is None
        client = self._http_client or httpx.AsyncClient(timeout=self._timeout_s)
        try:
            try:
                response = await client.post(
                    f"{self._base_url}/api/v2/compute/jobs", json=body, headers=self._headers()
                )
            except (httpx.ConnectError, httpx.TimeoutException) as exc:
                raise RemlCellTransportError(f"compute cell unreachable: {exc}") from exc
            except httpx.HTTPError as exc:
                raise RemlCellTransportError(f"compute cell transport failed: {exc}") from exc
            if response.status_code != 200:
                denial_code, detail = _denial_of(response)
                raise RemlCellRejectedError(response.status_code, denial_code, detail)
            return _parse_estimate(response.json())
        finally:
            if owns_client:
                await client.aclose()

    async def estimate_blup(
        self,
        inputs: dict,
        *,
        assumptions: str,
        reml_public_id: str,
    ) -> BlupEstimate:
        """Run one ``blup-mme`` Henderson solve through the cell job contract.

        Args:
            inputs: ``build_blup_inputs`` output carrying the observation
                data, model structure, and the exact ``reml-ai`` variances.
            assumptions: explicit model assumptions for the job provenance.
            reml_public_id: public identity of the upstream REML job;
                stored as the BLUP job's source ref and joined into the
                intent identity so lineage stays precise.

        Raises:
            ComputeCellError: invalid caller-side arguments.
            ComputeCellRejectedError: the cell refused (singular model,
                invalid inputs, budgets). Surfaced, never defaulted.
            ComputeCellTransportError: unreachable cell or off-contract reply.
        """
        if not assumptions or not assumptions.strip():
            raise ComputeCellError("blup-mme requires explicit model assumptions")
        code, key = blup_intent_identity(BLUP_METHOD, inputs, reml_public_id)
        body = {
            "code": code,
            "method": BLUP_METHOD,
            "inputs": inputs,
            "sourceRefs": [reml_public_id.strip()],
            "assumptions": assumptions.strip(),
            "idempotencyKey": key,
        }
        owns_client = self._http_client is None
        client = self._http_client or httpx.AsyncClient(timeout=self._timeout_s)
        try:
            try:
                response = await client.post(
                    f"{self._base_url}/api/v2/compute/jobs", json=body, headers=self._headers()
                )
            except (httpx.ConnectError, httpx.TimeoutException) as exc:
                raise ComputeCellTransportError(f"compute cell unreachable: {exc}") from exc
            except httpx.HTTPError as exc:
                raise ComputeCellTransportError(f"compute cell transport failed: {exc}") from exc
            if response.status_code != 200:
                denial_code, detail = _denial_of(response)
                raise ComputeCellRejectedError(response.status_code, denial_code, detail)
            return _parse_blup(response.json())
        finally:
            if owns_client:
                await client.aclose()

    async def submit_pedigree(
        self,
        inputs: dict,
        *,
        assumptions: str,
    ) -> PedigreeEstimate:
        """Run one ``pedigree-relationship`` construction through the cell
        job contract.

        Args:
            inputs: ``build_pedigree_inputs`` output carrying the canonical
                triples (individuals in topological order with sire/dam
                names or nulls).
            assumptions: explicit model assumptions for the job provenance
                (founder convention, ancestor-closure expansion policy).

        Source refs stay empty: germplasm integer keys are not UUIDs and
        no observation-UUID scheme exists; the triples persist in full in
        the job inputs instead. Raises like ``estimate_blup``: caller
        errors, cell rejections (malformed pedigree stays a refusal, never
        a silent identity fallback), transport failures.
        """
        if not assumptions or not assumptions.strip():
            raise ComputeCellError("pedigree-relationship requires explicit assumptions")
        code, key = pedigree_intent_identity(PEDIGREE_METHOD, inputs)
        body = {
            "code": code,
            "method": PEDIGREE_METHOD,
            "inputs": inputs,
            "sourceRefs": [],
            "assumptions": assumptions.strip(),
            "idempotencyKey": key,
        }
        owns_client = self._http_client is None
        client = self._http_client or httpx.AsyncClient(timeout=self._timeout_s)
        try:
            try:
                response = await client.post(
                    f"{self._base_url}/api/v2/compute/jobs", json=body, headers=self._headers()
                )
            except (httpx.ConnectError, httpx.TimeoutException) as exc:
                raise ComputeCellTransportError(f"compute cell unreachable: {exc}") from exc
            except httpx.HTTPError as exc:
                raise ComputeCellTransportError(f"compute cell transport failed: {exc}") from exc
            if response.status_code != 200:
                denial_code, detail = _denial_of(response)
                raise ComputeCellRejectedError(response.status_code, denial_code, detail)
            return _parse_pedigree(response.json())
        finally:
            if owns_client:
                await client.aclose()


def _denial_of(response: httpx.Response) -> tuple[str, str]:
    try:
        error = response.json().get("error", {})
        return str(error.get("code", "unknown")), str(error.get("message", response.text[:200]))
    except ValueError:
        return "unknown", response.text[:200]


def _parse_estimate(body: object) -> RemlEstimate:
    """Parse a 200 job view into an estimate, failing closed on drift."""
    if not isinstance(body, dict):
        raise RemlCellTransportError("compute cell returned a non-object job")
    if body.get("method") != METHOD:
        raise RemlCellTransportError(
            f"compute cell returned method {body.get('method')!r}, want {METHOD!r}"
        )
    if body.get("kernelVersion") != KERNEL_VERSION:
        raise RemlCellTransportError(
            f"compute cell returned kernel {body.get('kernelVersion')!r}, want {KERNEL_VERSION!r}"
        )
    result = body.get("result")
    if not isinstance(result, dict):
        raise RemlCellTransportError("compute cell job carries no result object")
    try:
        var_a = float(result["varA"])
        var_e = float(result["varE"])
        heritability = float(result["heritability"])
        iterations = int(result["iterations"])
        converged = bool(result["converged"])
        boundary_solution = result["boundarySolution"]
        boundary_kkt_score = float(result["boundaryKktScore"])
    except (KeyError, TypeError, ValueError) as exc:
        raise RemlCellTransportError(f"compute cell result is off-contract: {exc}") from exc
    if not isinstance(boundary_solution, bool):
        raise RemlCellTransportError(
            "compute cell result carries no boundary marking (stale contract?)"
        )
    for name, value in (
        ("varA", var_a),
        ("varE", var_e),
        ("heritability", heritability),
        ("boundaryKktScore", boundary_kkt_score),
    ):
        if not math.isfinite(value):
            raise RemlCellTransportError(f"compute cell returned non-finite {name}")
    # Boundary optima are exactly 0.0 by construction; anything else must
    # be strictly interior. Negatives are unrepresentable: the cell never
    # emits them (no clipping exists anywhere on this path).
    if var_a < 0 or var_e <= 0 or not 0 <= heritability <= 1:
        raise RemlCellTransportError("compute cell variance estimate is out of range")
    if (var_a == 0.0) != boundary_solution:
        raise RemlCellTransportError("compute cell boundary marking disagrees with the estimate")
    if not converged:
        # The cell never stores unconverged jobs; seeing one means the
        # contract changed under us. Fail closed, do not consume it.
        raise RemlCellTransportError("compute cell returned an unconverged estimate")
    digest = body.get("inputsDigest")
    if not isinstance(digest, str) or len(digest) != 64:
        raise RemlCellTransportError("compute cell job carries no valid inputs digest")
    public_id = body.get("publicId")
    if not isinstance(public_id, str) or not public_id.strip():
        raise RemlCellTransportError("compute cell job carries no public identity")
    return RemlEstimate(
        var_a=var_a,
        var_e=var_e,
        heritability=heritability,
        iterations=iterations,
        converged=True,
        boundary_solution=boundary_solution,
        boundary_kkt_score=boundary_kkt_score,
        code=str(body.get("code", "")),
        kernel_version=str(body.get("kernelVersion", "")),
        inputs_digest=digest,
        replayed=bool(body.get("replayed", False)),
        public_id=public_id,
    )


def build_blup_inputs(
    y: list[float],
    x_rows: list[list[float]],
    z_rows: list[list[float]],
    a_inv_rows: list[list[float]],
    a_diag: list[float],
    var_a: float,
    var_e: float,
) -> dict:
    """Encode observation-derived data as ``blup-mme`` method inputs.

    Args:
        y: phenotype vector (length n), same order as the REML input.
        x_rows: fixed-effects design rows (n x p, row-major), same matrix
            shape the REML input carried.
        z_rows: random-effects design rows (n x q, row-major).
        a_inv_rows: relationship precision rows (q x q, row-major) — the
            derived ``relationshipInverse`` shipped by the authoritative
            ``pedigree-relationship`` job over the same group order as
            the ``Z`` columns, or the explicit identity for the marked
            ``NO_PEDIGREE_AVAILABLE`` policy.
        a_diag: relationship diagonal (length q) — the actual shipped
            ``A`` diagonal over the same order (inbreeding-aware). It
            defines the per-individual genetic-variance denominator for
            reliability; carried by value, never recomputed here.
        var_a: additive variance exactly as returned by ``reml-ai``
            (0.0 admitted only as the certified boundary state).
        var_e: residual variance exactly as returned by ``reml-ai``
            (strictly positive; R = varE * I must stay invertible).

    Row i of y, X, and Z describes the same observation; solution u[j]
    belongs to Z column j. Ordering is the caller's responsibility and is
    preserved verbatim.
    """
    n = len(y)
    if n == 0:
        raise ComputeCellError("blup-mme needs at least one observation")
    if n > MAX_BLUP_OBSERVATIONS:
        raise ComputeCellError(
            f"blup-mme observation count {n} exceeds the cell budget ({MAX_BLUP_OBSERVATIONS})"
        )
    if len(x_rows) != n or len(z_rows) != n:
        raise ComputeCellError("blup-mme design rows must match the observation count")
    _require_finite_vector([float(v) for v in y], "phenotypes")
    p = len(x_rows[0]) if x_rows else 0
    q = len(z_rows[0]) if z_rows else 0
    if p == 0 or q == 0:
        raise ComputeCellError("blup-mme design matrices must have at least one column")
    if p > MAX_BLUP_GROUPS or q > MAX_BLUP_GROUPS:
        raise ComputeCellError(
            f"blup-mme design dimensions exceed the cell budget ({MAX_BLUP_GROUPS})"
        )
    if len(a_inv_rows) != q or any(len(row) != q for row in a_inv_rows):
        raise ComputeCellError("blup-mme precision matrix must be square over the groups")
    if len(a_diag) != q:
        raise ComputeCellError("blup-mme relationship diagonal must match the group count")
    flat_x: list[float] = []
    for row in x_rows:
        if len(row) != p:
            raise ComputeCellError("blup-mme fixed-effects rows are ragged")
        flat_x.extend(float(v) for v in row)
    flat_z: list[float] = []
    for row in z_rows:
        if len(row) != q:
            raise ComputeCellError("blup-mme random-effects rows are ragged")
        flat_z.extend(float(v) for v in row)
    flat_a: list[float] = []
    for row in a_inv_rows:
        flat_a.extend(float(v) for v in row)
    flat_diag = [float(v) for v in a_diag]
    _require_finite_vector(flat_x, "fixed effects")
    _require_finite_vector(flat_z, "random effects")
    _require_finite_vector(flat_a, "precision matrix")
    _require_finite_vector(flat_diag, "relationship diagonal")
    for v in flat_diag:
        if v <= 0:
            raise ComputeCellError("blup-mme relationship diagonal must be positive")
    if (
        isinstance(var_a, bool)
        or not isinstance(var_a, (int, float))
        or not math.isfinite(var_a)
        or var_a < 0
    ):
        raise ComputeCellError("blup-mme var_a must be finite and non-negative")
    if (
        isinstance(var_e, bool)
        or not isinstance(var_e, (int, float))
        or not math.isfinite(var_e)
        or var_e <= 0
    ):
        raise ComputeCellError("blup-mme var_e must be finite and positive")
    return {
        "kind": BLUP_METHOD,
        "phenotypes": [float(v) for v in y],
        "fixedEffects": {"rows": n, "cols": p, "valuesRowMajor": flat_x},
        "randomEffects": {"rows": n, "cols": q, "valuesRowMajor": flat_z},
        "relationshipInverse": {"rows": q, "cols": q, "valuesRowMajor": flat_a},
        "aDiagonal": flat_diag,
        "varA": float(var_a),
        "varE": float(var_e),
    }


def blup_intent_identity(method: str, inputs: dict, reml_public_id: str) -> tuple[str, str]:
    """Deterministic (code, idempotency key) for one BLUP intent.

    Same method + same inputs + same upstream REML job always yield the
    same identity, so a retry replays instead of duplicating. The upstream
    REML identity joins the derivation so two distinct REML jobs never
    collapse into one BLUP job even if their resolved variances coincide:
    estimate history stays append-only with precise lineage.
    """
    if not reml_public_id or not reml_public_id.strip():
        raise ComputeCellError("blup-mme requires the upstream REML job identity")
    canonical = json.dumps(inputs, sort_keys=True, separators=(",", ":"))
    digest = hashlib.sha256(f"{method}|{canonical}|{reml_public_id}".encode()).hexdigest()
    return f"blup-{digest[:16]}", f"blup-cell-{digest[:24]}"


def _parse_blup(body: object) -> BlupEstimate:
    """Parse a 200 BLUP job view into a solution, failing closed on drift."""
    if not isinstance(body, dict):
        raise ComputeCellTransportError("compute cell returned a non-object job")
    if body.get("method") != BLUP_METHOD:
        raise ComputeCellTransportError(
            f"compute cell returned method {body.get('method')!r}, want {BLUP_METHOD!r}"
        )
    if body.get("kernelVersion") != BLUP_KERNEL_VERSION:
        raise ComputeCellTransportError(
            f"compute cell returned kernel {body.get('kernelVersion')!r}, "
            f"want {BLUP_KERNEL_VERSION!r}"
        )
    result = body.get("result")
    if not isinstance(result, dict):
        raise ComputeCellTransportError("compute cell job carries no result object")
    try:
        beta = [float(v) for v in result["beta"]]
        breeding_values = [float(v) for v in result["breedingValues"]]
        pev = [float(v) for v in result["predictionErrorVariance"]]
        reliability_raw = result["reliability"]
        reliability_status = str(result["reliabilityStatus"])
        boundary_solution = result["boundarySolution"]
    except (KeyError, TypeError, ValueError) as exc:
        raise ComputeCellTransportError(f"compute cell result is off-contract: {exc}") from exc
    if not isinstance(boundary_solution, bool):
        raise ComputeCellTransportError(
            "compute cell result carries no boundary marking (stale contract?)"
        )
    if not isinstance(reliability_raw, list):
        raise ComputeCellTransportError("compute cell reliability is off-contract")
    reliability: list[float | None] = []
    for v in reliability_raw:
        if v is None:
            reliability.append(None)
            continue
        try:
            reliability.append(float(v))
        except (TypeError, ValueError) as exc:
            raise ComputeCellTransportError(
                f"compute cell reliability is off-contract: {exc}"
            ) from exc
    if reliability_status not in (
        "DEFINED",
        "UNDEFINED_ZERO_GENETIC_VARIANCE",
    ):
        raise ComputeCellTransportError(
            f"compute cell reliability status {reliability_status!r} is off-contract"
        )
    for name, value in (("beta", beta), ("breedingValues", breeding_values), ("pev", pev)):
        if not value:
            raise ComputeCellTransportError(f"compute cell returned empty {name}")
        for v in value:
            if not math.isfinite(v):
                raise ComputeCellTransportError(f"compute cell returned non-finite {name}")
    if not (len(breeding_values) == len(pev) == len(reliability)):
        raise ComputeCellTransportError(
            "compute cell solution, PEV, and reliability lengths disagree"
        )
    for v in reliability:
        if v is not None and not math.isfinite(v):
            raise ComputeCellTransportError("compute cell returned non-finite reliability")
    # A marked boundary job must carry the exact-zero solution the cell
    # guarantees; anything else is contract drift. The reverse needs no
    # check: an interior solve may legitimately return zeros (data fully
    # explained by fixed effects), and that stays a valid interior result.
    if boundary_solution and not all(v == 0.0 for v in breeding_values):
        raise ComputeCellTransportError("compute cell boundary job carries a non-zero solution")
    # Boundary marking and reliability status must agree: undefined
    # reliability is exactly the zero-genetic-variance state, and the
    # defined state must carry no nulls.
    if boundary_solution != (reliability_status == "UNDEFINED_ZERO_GENETIC_VARIANCE"):
        raise ComputeCellTransportError(
            "compute cell boundary marking disagrees with the reliability status"
        )
    if boundary_solution:
        if not all(v == 0.0 for v in pev) or any(v is not None for v in reliability):
            raise ComputeCellTransportError(
                "compute cell boundary job carries non-zero PEV or defined reliability"
            )
    elif any(v is None for v in reliability):
        raise ComputeCellTransportError("compute cell interior job carries undefined reliability")
    digest = body.get("inputsDigest")
    if not isinstance(digest, str) or len(digest) != 64:
        raise ComputeCellTransportError("compute cell job carries no valid inputs digest")
    public_id = body.get("publicId")
    if not isinstance(public_id, str) or not public_id.strip():
        raise ComputeCellTransportError("compute cell job carries no public identity")
    return BlupEstimate(
        beta=beta,
        breeding_values=breeding_values,
        pev=pev,
        reliability=reliability,
        reliability_status=reliability_status,
        boundary_solution=boundary_solution,
        code=str(body.get("code", "")),
        kernel_version=str(body.get("kernelVersion", "")),
        inputs_digest=digest,
        replayed=bool(body.get("replayed", False)),
        public_id=public_id,
    )


#: Method identifier for pedigree relationship construction.
PEDIGREE_METHOD = "pedigree-relationship"
#: Kernel version the cell records for this method (one version per owning
#: kernel module).
PEDIGREE_KERNEL_VERSION = "pedigree-1"

#: Population budget mirrored from the cell contract
#: (``MAX_PEDIGREE_INDIVIDUALS``); the cell remains the enforcing authority.
MAX_PEDIGREE_INDIVIDUALS = 200


@dataclass(frozen=True)
class PedigreeEstimate:
    """A stored cell pedigree relationship result. ``a_inverse`` is the
    row-major q x q Henderson-direct inverse over ``individuals`` order;
    ``a_matrix`` is the canonical row-major q x q relationship matrix in
    the same order (consumed by ``reml-ai``); ``inbreeding`` carries F
    per individual in the same order."""

    individuals: list[str]
    a_inverse: list[float]
    a_matrix: list[float]
    inbreeding: list[float]
    code: str
    kernel_version: str
    inputs_digest: str
    replayed: bool
    public_id: str


def build_pedigree_inputs(
    individuals: list[str],
    sires: list[str | None],
    dams: list[str | None],
) -> dict:
    """Encode pedigree triples as ``pedigree-relationship`` method inputs.

    Args:
        individuals: canonical topological order over the expanded
            ancestor closure (parents precede offspring); the same order
            the inverse rows/columns follow. Observed genotypes by name,
            ancestors by authoritative public-id string.
        sires/dams: parent per position in the same mixed space, None
            for unknown (base founder). A named parent must be a member
            of ``individuals`` (closure completeness is the caller's
            responsibility to verify, the Rust cell's to guarantee).

    The cell validates topology and rejects malformed pedigrees instead
    of repairing them; this builder checks shape and identifier hygiene
    so malformed payloads fail before any submit.
    """
    n = len(individuals)
    if n == 0:
        raise ComputeCellError("pedigree-relationship needs at least one individual")
    if n > MAX_PEDIGREE_INDIVIDUALS:
        raise ComputeCellError(
            f"pedigree population {n} exceeds the cell budget ({MAX_PEDIGREE_INDIVIDUALS})"
        )
    if len(sires) != n or len(dams) != n:
        raise ComputeCellError("pedigree sire/dam lists must match the population")
    for name in individuals:
        _require_pedigree_id(name)
    members = set(individuals)
    if len(members) != n:
        raise ComputeCellError("duplicate pedigree individual")
    for parent in list(sires) + list(dams):
        if parent is None:
            continue
        _require_pedigree_id(parent)
        if parent not in members:
            raise ComputeCellError(f"pedigree parent {parent!r} is not a pedigree member")
    return {
        "kind": PEDIGREE_METHOD,
        "individuals": list(individuals),
        "sires": list(sires),
        "dams": list(dams),
    }


def _require_pedigree_id(value: object) -> None:
    if not isinstance(value, str) or not value.strip() or len(value) > 128:
        raise ComputeCellError(f"invalid pedigree identifier: {value!r}")
    if value.strip() != value:
        raise ComputeCellError(f"padded pedigree identifier: {value!r}")


def pedigree_intent_identity(method: str, inputs: dict) -> tuple[str, str]:
    """Deterministic (code, idempotency key) for one pedigree intent.

    Same method + same canonical triples always yield the same identity,
    so retries replay. Any pedigree edit (new link, new member, new
    order) is a new intent with its own job: relationship history stays
    append-only.
    """
    canonical = json.dumps(inputs, sort_keys=True, separators=(",", ":"))
    digest = hashlib.sha256(f"{method}|{canonical}".encode()).hexdigest()
    return f"ped-{digest[:16]}", f"ped-cell-{digest[:24]}"


def _parse_pedigree(body: object) -> PedigreeEstimate:
    """Parse a 200 pedigree job view into a relationship result."""
    if not isinstance(body, dict):
        raise ComputeCellTransportError("compute cell returned a non-object job")
    if body.get("method") != PEDIGREE_METHOD:
        raise ComputeCellTransportError(
            f"compute cell returned method {body.get('method')!r}, want {PEDIGREE_METHOD!r}"
        )
    if body.get("kernelVersion") != PEDIGREE_KERNEL_VERSION:
        raise ComputeCellTransportError(
            f"compute cell returned kernel {body.get('kernelVersion')!r}, "
            f"want {PEDIGREE_KERNEL_VERSION!r}"
        )
    result = body.get("result")
    if not isinstance(result, dict):
        raise ComputeCellTransportError("compute cell job carries no result object")
    try:
        view = result["relationshipInverse"]
        rows, cols = int(view["rows"]), int(view["cols"])
        flat = [float(v) for v in view["valuesRowMajor"]]
        inbreeding = [float(v) for v in result["inbreeding"]]
    except (KeyError, TypeError, ValueError) as exc:
        raise ComputeCellTransportError(f"compute cell result is off-contract: {exc}") from exc
    if rows <= 0 or rows != cols or len(flat) != rows * cols:
        raise ComputeCellTransportError("compute cell inverse has invalid dimensions")
    # The canonical A ships in the same result (pedigree-1 with the
    # dual-matrix representation). A stored job predating it carries no
    # A: reject explicitly as stale instead of falling back to identity.
    try:
        canon = result["relationship"]
        c_rows, c_cols = int(canon["rows"]), int(canon["cols"])
        a_flat = [float(v) for v in canon["valuesRowMajor"]]
    except (KeyError, TypeError, ValueError) as exc:
        raise ComputeCellTransportError(
            f"stale pedigree result (predates the canonical A representation): {exc}"
        ) from exc
    if c_rows != rows or c_cols != rows or len(a_flat) != rows * rows:
        raise ComputeCellTransportError("compute cell relationship mismatches the population")
    if len(inbreeding) != rows:
        raise ComputeCellTransportError("compute cell inbreeding mismatches the population")
    for value in flat + inbreeding + a_flat:
        if not math.isfinite(value):
            raise ComputeCellTransportError("compute cell returned non-finite relationship")
    for value in inbreeding:
        if value < 0:
            raise ComputeCellTransportError("compute cell returned negative inbreeding")
    digest = body.get("inputsDigest")
    if not isinstance(digest, str) or len(digest) != 64:
        raise ComputeCellTransportError("compute cell job carries no valid inputs digest")
    public_id = body.get("publicId")
    if not isinstance(public_id, str) or not public_id.strip():
        raise ComputeCellTransportError("compute cell job carries no public identity")
    individuals = _pedigree_order_of(body.get("inputs"), rows)
    return PedigreeEstimate(
        individuals=individuals,
        a_inverse=flat,
        a_matrix=a_flat,
        inbreeding=inbreeding,
        code=str(body.get("code", "")),
        kernel_version=str(body.get("kernelVersion", "")),
        inputs_digest=digest,
        replayed=bool(body.get("replayed", False)),
        public_id=public_id,
    )


def _pedigree_order_of(inputs: object, n: int) -> list[str]:
    """Recover the canonical individual order from echoed job inputs so the
    service can permute the inverse into analysis order without keeping
    parallel state. Fails closed when the echo is absent or misshapen."""
    if not isinstance(inputs, dict):
        raise ComputeCellTransportError("compute cell job carries no inputs echo")
    members = inputs.get("individuals")
    if not isinstance(members, list) or len(members) != n:
        raise ComputeCellTransportError("compute cell inputs echo mismatches the population")
    order = [str(name) for name in members]
    if len(set(order)) != n:
        raise ComputeCellTransportError("compute cell inputs echo has duplicate members")
    return order
