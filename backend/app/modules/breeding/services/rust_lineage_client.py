"""Thin client for Rust pedigree-lineage authority.

Purpose: resolve pedigree parentage for the estimate-from-db
breeding-value workflow from the authoritative Rust domain cells
instead of the legacy Python tables. Two Rust reads, no local state:

1. Germplasm cell ``GET /api/v2/germplasm/accessions/by-number/{number}``
   maps each analysis genotype name (used as the accession lookup key)
   to its authoritative accession public id. A 404 means the genotype
   has no Rust identity and resolves as a founder; it is never an
   error.
2. Breeding cell ``POST /api/v2/breeding/pedigree-lineage`` resolves
   the found public ids to the canonical ancestor closure:
   (individual, sire, dam) triples in topological order with the
   producing actual cross per position, plus an ``observed`` flag per
   position distinguishing requested analysis individuals from
   ancestors added by expansion (no observations exist for those).

This module owns contract encoding, authentication propagation, and
response/error mapping only. It performs no pedigree mathematics, no
ordering, and no traversal: no Kahn sorting, no ancestry recursion, no
relationship coefficients, no A-matrix work. Ordering and expansion
arrive from Rust; the only local data movement is the
public-id-to-name mapping the service needs for its
observation-aligned matrices (ancestors keep their authoritative
public-id strings).

Non-responsibilities: observation queries (the service), the lineage
semantics themselves (the breeding cell), accession identity (the
germplasm cell), and all numerical science (the compute cell).
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field

import httpx


logger = logging.getLogger(__name__)

#: Status values: the service-facing vocabulary keeps the retired Python
#: resolver's values so the service response shape (``pedigree_source``)
#: stays stable across the move. The Rust wire status for available
#: lineage is ``AVAILABLE`` (see ``RUST_AVAILABLE``); it is mapped on
#: parse, never exposed to callers of ``resolve_analysis_pedigree``.
PEDIGREE_AVAILABLE = "PEDIGREE_AVAILABLE"
NO_PEDIGREE = "NO_PEDIGREE_AVAILABLE"

#: Rust wire status for available lineage (breeding cell contract).
#: ``NO_PEDIGREE`` is identical on the wire and in the service.
RUST_AVAILABLE = "AVAILABLE"

#: Lineage resolution never expands beyond this many individuals; mirrors
#: the breeding cell's ``MAX_LINEAGE_INDIVIDUALS`` so oversized requests
#: fail before any network touch. The cell remains the enforcing
#: authority.
MAX_LINEAGE_INDIVIDUALS = 200


class RustLineageError(Exception):
    """Base error for Rust lineage resolution."""


class RustLineageDeniedError(RustLineageError):
    """The Rust cell refused the caller (authentication, tenant scope,
    or an invalid lineage the cell rejected). Carries the stable denial
    code; never retried with defaults."""

    def __init__(self, status: int, code: str, message: str) -> None:
        super().__init__(f"rust cell refused (HTTP {status}, {code}): {message}")
        self.status = status
        self.code = code
        self.message = message


class RustLineageTransportError(RustLineageError):
    """The Rust cell could not be reached or answered outside the
    lineage contract."""


@dataclass(frozen=True)
class RustLineage:
    """One breeding-cell lineage resolution over the expanded ancestor
    closure, in canonical topological order. ``status`` is the Rust wire
    value (``AVAILABLE`` or ``NO_PEDIGREE_AVAILABLE``). ``sires``/``dams``
    carry parent public ids (None is an unknown founder); ``cross_refs``
    carries the producing actual cross per position (None exactly when
    both parents are unknown); ``observed`` marks per position whether
    the individual belongs to the requested analysis set (``True``) or
    was added by ancestor expansion (``False`` — no observations exist
    for these positions)."""

    status: str
    individuals: tuple[str, ...] = ()
    sires: tuple[str | None, ...] = ()
    dams: tuple[str | None, ...] = ()
    cross_refs: tuple[str | None, ...] = ()
    observed: tuple[bool, ...] = ()


@dataclass(frozen=True)
class AnalysisPedigree:
    """Lineage mapped back to analysis genotype names (the service's
    observation identity), expanded to the ancestor closure. Individuals
    are names where the analysis set provides one, else the ancestor's
    authoritative public-id string (opaque, never invented): genotypes
    with no Rust identity lead as explicit sorted founders, then the
    cell's topological order over requested individuals plus ancestors.
    ``sires``/``dams`` live in the same mixed space; every non-None
    parent is a member of ``individuals`` (closure completeness, checked
    on parse). ``observed`` parallels ``individuals``: ``True`` for
    analysis genotypes with observations, ``False`` for ancestor-only
    positions whose design-matrix column stays zero. ``cross_refs``
    stays in public-id space for provenance: the Rust domain records
    that justified this resolution."""

    status: str
    individuals: tuple[str, ...] = ()
    sires: tuple[str | None, ...] = ()
    dams: tuple[str | None, ...] = ()
    linked: tuple[str, ...] = field(default_factory=tuple)
    cross_refs: tuple[str | None, ...] = field(default_factory=tuple)
    observed: tuple[bool, ...] = field(default_factory=tuple)


def _denial_of(response: httpx.Response) -> tuple[str, str]:
    try:
        error = response.json().get("error", {})
        return str(error.get("code", "unknown")), str(error.get("message", response.text[:200]))
    except ValueError:
        return "unknown", response.text[:200]


class RustLineageClient:
    """Resolve pedigree lineage through the Rust domain cells.

    The client is deliberately thin: two typed reads plus a
    public-id-to-name mapping. Pass an ``httpx.AsyncClient`` (e.g. with
    a mock transport) in tests to avoid the network.
    """

    def __init__(
        self,
        breeding_base_url: str,
        germplasm_base_url: str,
        tenant_id: str,
        actor_id: str,
        timeout_s: float = 60.0,
        authorization: str | None = None,
        http_client: httpx.AsyncClient | None = None,
    ) -> None:
        if not tenant_id or not actor_id:
            raise RustLineageError("rust lineage requires tenant and actor identity")
        if not breeding_base_url or not germplasm_base_url:
            raise RustLineageError("rust lineage requires both cell gateway URLs")
        self._breeding = breeding_base_url.rstrip("/")
        self._germplasm = germplasm_base_url.rstrip("/")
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

    def _client(self) -> tuple[httpx.AsyncClient, bool]:
        if self._http_client is not None:
            return self._http_client, False
        return httpx.AsyncClient(timeout=self._timeout_s), True

    async def accession_id_for_number(self, number: str) -> str | None:
        """Map an accession number to its authoritative public id.

        Returns None when the number names no accession in this tenant's
        scope (404): no Rust identity means founder semantics
        downstream, never an error. Cross-tenant numbers are invisible
        by the cell's tenant scoping and resolve the same way. A lookup
        key that cannot be an accession number under the cell's frozen
        contract (``[A-Za-z0-9._:-]{1,128}``) is not looked up at all:
        analysis genotype names are observation labels and may contain
        spaces or other display characters that no accession number can
        carry, so the answer is definitionally absent. The cell remains
        the enforcing authority for everything actually submitted.
        """
        if not isinstance(number, str) or not number.strip():
            raise RustLineageError(f"invalid accession lookup key: {number!r}")
        key = number.strip()
        if len(key) > 128 or not all(ch.isascii() and (ch.isalnum() or ch in "-_.:") for ch in key):
            logger.debug("accession lookup skipped for non-number key %r", number)
            return None
        client, owns = self._client()
        try:
            try:
                response = await client.get(
                    f"{self._germplasm}/api/v2/germplasm/accessions/by-number/{key}",
                    headers=self._headers(),
                )
            except (httpx.ConnectError, httpx.TimeoutException) as exc:
                raise RustLineageTransportError(f"germplasm cell unreachable: {exc}") from exc
            except httpx.HTTPError as exc:
                raise RustLineageTransportError(f"germplasm cell transport failed: {exc}") from exc
            if response.status_code == 404:
                return None
            if response.status_code != 200:
                code, detail = _denial_of(response)
                raise RustLineageDeniedError(response.status_code, code, detail)
            return _parse_accession(response.json())
        finally:
            if owns:
                await client.aclose()

    async def resolve_lineage(self, individual_ids: list[str]) -> RustLineage:
        """Resolve canonical triples for accession public ids.

        Raises:
            RustLineageError: empty/oversized/duplicate request, or the
                cell rejected the lineage as malformed (422 stays an
                answer: invalid pedigree, never a silent founder).
            RustLineageDeniedError: the cell refused the caller.
            RustLineageTransportError: unreachable cell or off-contract
                reply.
        """
        if not individual_ids:
            raise RustLineageError("lineage resolution needs at least one individual")
        if len(individual_ids) > MAX_LINEAGE_INDIVIDUALS:
            raise RustLineageError(
                f"lineage population {len(individual_ids)} exceeds the cell budget "
                f"({MAX_LINEAGE_INDIVIDUALS})"
            )
        if len(set(individual_ids)) != len(individual_ids):
            raise RustLineageError("duplicate individual in lineage resolution")
        client, owns = self._client()
        try:
            try:
                response = await client.post(
                    f"{self._breeding}/api/v2/breeding/pedigree-lineage",
                    json={"individuals": list(individual_ids)},
                    headers=self._headers(),
                )
            except (httpx.ConnectError, httpx.TimeoutException) as exc:
                raise RustLineageTransportError(f"breeding cell unreachable: {exc}") from exc
            except httpx.HTTPError as exc:
                raise RustLineageTransportError(f"breeding cell transport failed: {exc}") from exc
            if response.status_code != 200:
                code, detail = _denial_of(response)
                if response.status_code == 422:
                    raise RustLineageError(f"invalid pedigree lineage ({code}): {detail}")
                raise RustLineageDeniedError(response.status_code, code, detail)
            return _parse_lineage(response.json())
        finally:
            if owns:
                await client.aclose()

    async def resolve_analysis_pedigree(self, genotype_names: list[str]) -> AnalysisPedigree:
        """Resolve pedigree for analysis genotype names via Rust authority,
        expanding the ancestor closure.

        Each name is used as the accession lookup key (presentation key
        only; the public id is the authoritative identity). Names with
        no accession resolve as founders. The cell expands every
        referenced parent with authoritative records; ancestors arrive
        as public-id strings (opaque, never invented) and take zero
        columns downstream. Malformed lineage raises; it never degrades.
        """
        names = [name for name in genotype_names if name is not None]
        if not names:
            raise RustLineageError("pedigree resolution needs at least one genotype")
        if len(set(names)) != len(names):
            raise RustLineageError("duplicate genotype in pedigree resolution")
        for name in names:
            if not isinstance(name, str) or not name.strip() or len(name) > 128:
                raise RustLineageError(f"invalid genotype identifier: {name!r}")

        uuid_of: dict[str, str] = {}
        for name in names:
            public_id = await self.accession_id_for_number(name)
            if public_id is not None:
                uuid_of[name] = public_id
        if not uuid_of:
            return AnalysisPedigree(status=NO_PEDIGREE)

        lineage = await self.resolve_lineage(list(uuid_of.values()))
        if lineage.status == NO_PEDIGREE:
            return AnalysisPedigree(status=NO_PEDIGREE)

        name_of = {uuid: name for name, uuid in uuid_of.items()}
        # Ancestors keep their authoritative public-id strings; analysis
        # members map back to names. No ordering or mathematics here —
        # pure per-position relabeling of the canonical Rust order.
        individuals: list[str] = []
        sires: list[str | None] = []
        dams: list[str | None] = []
        cross_refs: list[str | None] = []
        observed: list[bool] = []
        for individual, sire, dam, cross, is_observed in zip(
            lineage.individuals,
            lineage.sires,
            lineage.dams,
            lineage.cross_refs,
            lineage.observed,
        ):
            individuals.append(name_of.get(individual, individual))
            sires.append(name_of.get(sire, sire) if sire is not None else None)
            dams.append(name_of.get(dam, dam) if dam is not None else None)
            cross_refs.append(cross)
            observed.append(is_observed)
        # Closure completeness: every named parent must be a member of
        # the population (the cell guarantees this; the check fails
        # closed on contract drift, never by inventing a position).
        members = set(individuals)
        for parent in list(sires) + list(dams):
            if parent is not None and parent not in members:
                raise RustLineageTransportError(
                    "breeding cell lineage names a parent outside the population"
                )
        # Genotypes with no Rust identity never reached the cell: they join
        # as explicit founders. Parentless rows sort first (deterministic
        # and topologically valid — a founder may precede anyone), so the
        # triple set always covers the full analysis population the
        # service aligns its matrices over. Unmapped genotypes are
        # requested analysis members, hence observed.
        unmapped = sorted(set(names) - set(uuid_of))
        individuals = unmapped + individuals
        sires = [None] * len(unmapped) + sires
        dams = [None] * len(unmapped) + dams
        cross_refs = [None] * len(unmapped) + cross_refs
        observed = [True] * len(unmapped) + observed
        linked = tuple(
            sorted(name for name, sire, dam in zip(individuals, sires, dams) if sire or dam)
        )
        return AnalysisPedigree(
            status=PEDIGREE_AVAILABLE,
            individuals=tuple(individuals),
            sires=tuple(sires),
            dams=tuple(dams),
            linked=linked,
            cross_refs=tuple(cross_refs),
            observed=tuple(observed),
        )


def _parse_accession(body: object) -> str:
    if not isinstance(body, dict):
        raise RustLineageTransportError("germplasm cell returned a non-object accession")
    public_id = body.get("publicId")
    if not isinstance(public_id, str) or not public_id.strip():
        raise RustLineageTransportError("germplasm cell accession carries no public identity")
    return public_id.strip()


def _parse_lineage(body: object) -> RustLineage:
    """Parse a 200 lineage view, failing closed on shape drift."""
    if not isinstance(body, dict):
        raise RustLineageTransportError("breeding cell returned a non-object lineage")
    status = body.get("status")
    if status == NO_PEDIGREE:
        for key in ("individuals", "sires", "dams", "crossRefs", "observed"):
            if body.get(key, []) != []:
                raise RustLineageTransportError("breeding cell empty lineage carries triples")
        return RustLineage(status=NO_PEDIGREE)
    if status != RUST_AVAILABLE:
        raise RustLineageTransportError(f"breeding cell returned unknown lineage status {status!r}")
    try:
        individuals = [str(v) for v in body["individuals"]]
        sires = [None if v is None else str(v) for v in body["sires"]]
        dams = [None if v is None else str(v) for v in body["dams"]]
        cross_refs = [None if v is None else str(v) for v in body["crossRefs"]]
        observed = [bool(v) for v in body["observed"]]
    except (KeyError, TypeError) as exc:
        raise RustLineageTransportError(f"breeding cell lineage is off-contract: {exc}") from exc
    if not (len(individuals) == len(sires) == len(dams) == len(cross_refs) == len(observed) != 0):
        raise RustLineageTransportError("breeding cell lineage arrays disagree")
    if len(set(individuals)) != len(individuals):
        raise RustLineageTransportError("breeding cell lineage repeats an individual")
    # Ancestor expansion means the population may exceed the request set;
    # the cell's own budgets bound it. The service re-checks the
    # downstream cap before submitting any scientific job.
    return RustLineage(
        status=RUST_AVAILABLE,
        individuals=tuple(individuals),
        sires=tuple(sires),
        dams=tuple(dams),
        cross_refs=tuple(cross_refs),
        observed=tuple(observed),
    )
