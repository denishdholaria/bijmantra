"""Tests for the estimate-from-db REML migration.

The database is faked at the session boundary (rows shaped like the
Observation join); the compute cell is faked at the client boundary;
Rust pedigree lineage is faked at the lineage-client boundary. What
is real: the service's lineage construction (row filtering, factor
levels, one-hot designs), the scientific input contract, error
mapping, and the absence of the old fixed heritability. The legacy
Python pedigree resolver is retired: a spy test proves the migrated
path never imports it.
"""

import sys
from types import ModuleType, SimpleNamespace
from unittest.mock import patch

import pytest

from app.modules.breeding.services.breeding_value_service import breeding_value_service
from app.modules.breeding.services.reml_cell_client import (
    BlupEstimate,
    PedigreeEstimate,
    RemlCellRejectedError,
    RemlCellTransportError,
    RemlEstimate,
)
from app.modules.breeding.services.rust_lineage_client import (
    NO_PEDIGREE,
    PEDIGREE_AVAILABLE,
    AnalysisPedigree,
    RustLineageDeniedError,
    RustLineageError,
    RustLineageTransportError,
)


def _row(geno, study, value):
    return SimpleNamespace(germplasm_name=geno, study_name=study, value=value)


def _structured_rows():
    # 3 genotypes x 2 studies with a strong genotype signal + one None row.
    genos = ["G1", "G2", "G3"]
    values = {
        ("G1", "S1"): [13.2, 13.1],
        ("G2", "S1"): [10.9, 11.2],
        ("G3", "S1"): [9.3, 8.9],
        ("G1", "S2"): [10.8, 10.9],
        ("G2", "S2"): [9.1, 8.8],
        ("G3", "S2"): [6.7, 7.2],
    }
    rows = [
        _row(geno, study, value)
        for (geno, study), vals in values.items()
        for value in vals
    ]
    rows.append(_row("GHOST", "S1", None))
    return rows


class _FakeResult:
    def __init__(self, rows):
        self._rows = rows

    def all(self):
        return self._rows


class _FakeDb:
    def __init__(self, rows):
        self._rows = rows

    async def execute(self, stmt):
        return _FakeResult(self._rows)


class _FakeClient:
    """Recording stand-in for RemlCellClient using the real estimate shapes."""

    def __init__(self, estimate=None, error=None, blup=None, blup_error=None,
                 pedigree=None, pedigree_error=None):
        self.calls = []
        self.blup_calls = []
        self.pedigree_calls = []
        self._estimate = estimate
        self._error = error
        self._blup = blup
        self._blup_error = blup_error
        self._pedigree = pedigree
        self._pedigree_error = pedigree_error

    async def estimate(self, inputs, **kwargs):
        self.calls.append((inputs, kwargs))
        if self._error is not None:
            raise self._error
        return self._estimate

    async def estimate_blup(self, inputs, **kwargs):
        self.blup_calls.append((inputs, kwargs))
        if self._blup_error is not None:
            raise self._blup_error
        return self._blup

    async def submit_pedigree(self, inputs, **kwargs):
        self.pedigree_calls.append((inputs, kwargs))
        if self._pedigree_error is not None:
            raise self._pedigree_error
        return self._pedigree


def _estimate():
    return RemlEstimate(
        var_a=2.5,
        var_e=0.05,
        heritability=2.5 / 2.55,
        iterations=12,
        converged=True,
        boundary_solution=False,
        boundary_kkt_score=0.0,
        code="reml-abc",
        kernel_version="reml-1",
        inputs_digest="d" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000001",
    )


def _boundary_estimate():
    return RemlEstimate(
        var_a=0.0,
        var_e=1644416.84,
        heritability=0.0,
        iterations=44,
        converged=True,
        boundary_solution=True,
        boundary_kkt_score=-2.52,
        code="reml-bnd",
        kernel_version="reml-1",
        inputs_digest="e" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000002",
    )


def _blup(breeding_values=(1.99, -0.01, -1.98), boundary=False):
    n = len(breeding_values)
    if boundary:
        pev = [0.0] * n
        reliability = [None] * n
        status = "UNDEFINED_ZERO_GENETIC_VARIANCE"
    else:
        pev = [round(0.04 + 0.01 * i, 6) for i in range(n)]
        reliability = [round(0.9 - 0.05 * i, 4) for i in range(n)]
        status = "DEFINED"
    return BlupEstimate(
        beta=[10.5, 9.5],
        breeding_values=list(breeding_values),
        pev=pev,
        reliability=reliability,
        reliability_status=status,
        boundary_solution=boundary,
        code="blup-abc",
        kernel_version="blup-1",
        inputs_digest="f" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000003",
    )


async def _call(rows, client, lineage_client=None, **kwargs):
    params = {"tenant_id": "org.7", "actor_id": "user.9"}
    params.update(kwargs)
    if lineage_client is None:
        lineage_client = _FakeLineage(AnalysisPedigree(status=NO_PEDIGREE))
    return await breeding_value_service.get_breeding_values_from_db(
        db=_FakeDb(rows),
        study_db_ids=["S1", "S2"],
        trait_db_id="trait.YLD",
        reml_client=client,
        lineage_client=lineage_client,
        **params,
    )


class _FakeLineage:
    """Recording stand-in for RustLineageClient returning prebuilt
    name-space pedigree resolutions (the mapping the real client
    performs over Rust triples)."""

    def __init__(self, pedigree=None, error=None):
        self.calls = []
        self._pedigree = pedigree
        self._error = error

    async def resolve_analysis_pedigree(self, genotypes):
        self.calls.append(list(genotypes))
        if self._error is not None:
            raise self._error
        return self._pedigree


def _no_pedigree():
    return AnalysisPedigree(status=NO_PEDIGREE)


def _trio_pedigree():
    # Trio in topological order [G1, G2, G3=G1xG2] with Rust cross refs.
    return AnalysisPedigree(
        status=PEDIGREE_AVAILABLE,
        individuals=("G1", "G2", "G3"),
        sires=(None, None, "G1"),
        dams=(None, None, "G2"),
        linked=("G3",),
        cross_refs=(None, None, "01999999-0000-7000-8000-000000000021"),
        observed=(True, True, True),
    )


async def test_real_lineage_feeds_scientific_inputs():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    result = await _call(_structured_rows(), client)
    assert "error" not in result
    (inputs, kwargs) = client.calls[0]
    # Phenotypes come from the observed rows in join order; the None row
    # contributes nothing.
    assert inputs["phenotypes"] == [
        13.2, 13.1, 10.9, 11.2, 9.3, 8.9, 10.8, 10.9, 9.1, 8.8, 6.7, 7.2,
    ]
    assert inputs["fixedEffects"]["rows"] == 12
    assert inputs["fixedEffects"]["cols"] == 2
    assert inputs["randomEffects"]["rows"] == 12
    assert inputs["randomEffects"]["cols"] == 3
    # One-hot structure preserved verbatim from the lineage.
    assert inputs["randomEffects"]["valuesRowMajor"][:3] == [1.0, 0.0, 0.0]
    assert inputs["fixedEffects"]["valuesRowMajor"][:2] == [1.0, 0.0]
    # Identity relationship: the explicit no-pedigree policy.
    assert inputs["relationship"]["valuesRowMajor"] == [
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
    ]
    # No upstream relationship job: the REML lineage is explicitly empty.
    assert kwargs["source_refs"] == []
    assert "NO_PEDIGREE_AVAILABLE" in kwargs["assumptions"]
    # Inits are the data-derived neutral split, not an assumed h2.
    assert kwargs["init_var_a"] == pytest.approx(kwargs["init_var_e"])
    assert kwargs["init_var_a"] > 0
    # Provenance names the real lineage.
    assert "trait.YLD" in kwargs["assumptions"]
    assert "S1" in kwargs["assumptions"]


async def test_estimated_heritability_replaces_fixed_assumption():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    result = await _call(_structured_rows(), client)
    assert result["heritability_used"] == pytest.approx(2.5 / 2.55)
    assert result["heritability_used"] != 0.3
    assert result["heritability_source"] == "reml-ai-estimated"
    assert result["genetic_variance"] == pytest.approx(2.5)
    assert result["residual_variance"] == pytest.approx(0.05)
    assert result["variance_components"]["kernel_version"] == "reml-1"
    assert result["variance_components"]["observations"] == 12
    assert len(result["breeding_values"]) == 3
    # The None-only genotype carries no data and takes no EBV.
    assert {bv["individual_id"] for bv in result["breeding_values"]} == {"G1", "G2", "G3"}
    # EBVs come from the cell BLUP solution, mapped positionally: the
    # fake returns (1.99, -0.01, -1.98) for (G1, G2, G3).
    by_id = {bv["individual_id"]: bv for bv in result["breeding_values"]}
    assert by_id["G1"]["ebv"] == pytest.approx(1.99)
    assert by_id["G3"]["ebv"] == pytest.approx(-1.98)
    assert by_id["G1"]["rank"] == 1
    # Reliability is consumed verbatim from the authoritative cell
    # result — model-based, never the retired 0.5 placeholder.
    assert by_id["G1"]["reliability"] == pytest.approx(0.9)
    assert by_id["G1"]["pev"] == pytest.approx(0.04)
    assert by_id["G1"]["reliability_status"] == "DEFINED"
    # The BLUP job is provenance-linked to the REML job.
    assert result["blup_job"]["method"] == "blup-mme"
    assert result["blup_job"]["kernel_version"] == "blup-1"
    assert result["blup_job"]["boundary_solution"] is False
    assert (
        result["blup_job"]["upstream_reml_job"]
        == "01999999-0000-7000-8000-000000000001"
    )


async def test_empty_and_constant_data_fail_closed():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    assert (await _call([], client))["error"] == "No data found"
    assert (await _call([_row("G1", "S1", None)], client))["error"] == "No data found"
    assert client.calls == []

    constant = [_row("G1", "S1", 5.0), _row("G2", "S1", 5.0), _row("G1", "S2", 5.0)]
    failed = await _call(constant, client)
    assert failed["error_kind"] == "invalid"
    assert client.calls == []

    # As many environments as observations: no residual degrees of freedom.
    thin = [_row("G1", "S1", 5.0), _row("G2", "S2", 6.0)]
    failed = await _call(thin, client)
    assert failed["error_kind"] == "invalid"
    assert client.calls == []


async def test_non_finite_observations_fail_closed():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    rows = [_row("G1", "S1", 5.0), _row("G2", "S1", float("nan")), _row("G1", "S2", 6.0)]
    failed = await _call(rows, client)
    assert failed["error_kind"] == "invalid"
    assert client.calls == []


async def test_reml_failure_never_becomes_a_default():
    rejected = _FakeClient(error=RemlCellRejectedError(422, "invalid_input", "no"))
    failed = await _call(_structured_rows(), rejected)
    assert failed["error_kind"] == "estimation_failed"
    assert "error" in failed and "breeding_values" not in failed

    down = _FakeClient(error=RemlCellTransportError("refused"))
    failed = await _call(_structured_rows(), down)
    assert failed["error_kind"] == "cell_unavailable"
    assert "breeding_values" not in failed

    denied = _FakeClient(error=RemlCellRejectedError(403, "tenant_scope", "no"))
    failed = await _call(_structured_rows(), denied)
    assert failed["error_kind"] == "cell_denied"
    assert "tenant_scope" in failed["error"]
    assert "breeding_values" not in failed


async def test_default_client_preserves_tenant_actor_and_auth():
    seen = {}

    class _RecordingClient:
        def __init__(self, **kwargs):
            seen.update(kwargs)

        async def estimate(self, inputs, **kwargs):
            return _estimate()

        async def estimate_blup(self, inputs, **kwargs):
            seen["blup_inputs"] = inputs
            return _blup()

    with patch(
        "app.modules.breeding.services.reml_cell_client.RemlCellClient", _RecordingClient
    ):
        with patch(
            "app.core.config.settings.COMPUTE_CELL_GATEWAY_URL", "http://cell:9999"
        ):
            result = await _call(
                _structured_rows(), None, authorization="Bearer tok"
            )
    assert "error" not in result
    assert seen["tenant_id"] == "org.7"
    assert seen["actor_id"] == "user.9"
    assert seen["authorization"] == "Bearer tok"
    assert seen["base_url"] == "http://cell:9999"


async def test_boundary_estimate_flows_downstream_as_zero():
    """A KKT-certified boundary optimum reaches the caller as an explicit
    h2 = 0 state: the cell executes the boundary BLUP (no local
    short-circuit, no infinite lambda) and zero EBVs with zero PEV come
    back marked, while reliability is explicitly undefined (null), not
    a fabricated zero."""
    client = _FakeClient(estimate=_boundary_estimate(), blup=_blup((0.0, 0.0, 0.0), boundary=True))
    result = await _call(_structured_rows(), client)
    assert "error" not in result
    assert result["heritability_used"] == 0.0
    assert result["heritability_source"] == "reml-ai-boundary"
    assert result["genetic_variance"] == 0.0
    assert result["residual_variance"] == pytest.approx(1644416.84)
    assert result["variance_components"]["boundary_solution"] is True
    assert result["variance_components"]["boundary_kkt_score"] == pytest.approx(-2.52)
    assert result["blup_job"]["boundary_solution"] is True
    assert result["blup_job"]["reliability_status"] == "UNDEFINED_ZERO_GENETIC_VARIANCE"
    assert "note" in result
    assert "undefined" in result["note"]
    assert len(result["breeding_values"]) == 3
    for bv in result["breeding_values"]:
        assert bv["ebv"] == 0.0
        assert bv["pev"] == 0.0
        assert bv["reliability"] is None
        assert bv["reliability_status"] == "UNDEFINED_ZERO_GENETIC_VARIANCE"
    # The boundary BLUP executed in the cell (not skipped locally).
    assert len(client.blup_calls) == 1
    (blup_inputs, blup_kwargs) = client.blup_calls[0]
    assert blup_inputs["varA"] == 0.0
    assert blup_kwargs["reml_public_id"] == "01999999-0000-7000-8000-000000000002"


async def test_interior_response_carries_boundary_marking():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    result = await _call(_structured_rows(), client)
    assert result["variance_components"]["boundary_solution"] is False
    assert result["variance_components"]["boundary_kkt_score"] == 0.0


async def test_assumptions_record_replication_structure():
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    await _call(_structured_rows(), client)
    (inputs, kwargs) = client.calls[0]
    # 12 observations over 3x2 cells: two replicates per cell.
    assert "replicates" in kwargs["assumptions"]

    # One observation per cell: the GxE confounding caveat must be
    # recorded for interpreting the result (e.g. a zero variance).
    single = [
        _row("G1", "S1", 13.2),
        _row("G2", "S1", 10.9),
        _row("G3", "S1", 9.3),
        _row("G1", "S2", 10.8),
        _row("G2", "S2", 9.1),
        _row("G3", "S2", 6.7),
    ]
    await _call(single, client)
    (inputs2, kwargs2) = client.calls[1]
    assert "confounded with residual" in kwargs2["assumptions"]


async def test_migrated_path_never_touches_local_mme():
    """The legacy Python MME must not execute on the migrated path: with
    the local solver rigged to explode, the workflow still succeeds
    through the cell."""
    from app.modules.breeding.services import breeding_value_service as svc_module

    client = _FakeClient(estimate=_estimate(), blup=_blup())
    real_solve = svc_module.BreedingValueService.solve_mme

    def _exploding(self, *args, **kwargs):
        raise AssertionError("legacy local MME executed on the migrated path")

    svc_module.BreedingValueService.solve_mme = _exploding
    try:
        result = await _call(_structured_rows(), client)
    finally:
        svc_module.BreedingValueService.solve_mme = real_solve
    assert "error" not in result
    assert len(result["breeding_values"]) == 3
    assert len(client.blup_calls) == 1


async def test_blup_consumes_reml_variances_and_lineage():
    """The BLUP submit carries the exact REML variances (no recompute, no
    fallback) and links the upstream REML job identity."""
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    result = await _call(_structured_rows(), client)
    assert "error" not in result
    assert len(client.blup_calls) == 1
    (blup_inputs, blup_kwargs) = client.blup_calls[0]
    assert blup_inputs["kind"] == "blup-mme"
    assert blup_inputs["varA"] == pytest.approx(2.5)
    assert blup_inputs["varE"] == pytest.approx(0.05)
    # Same observation data and structure as the REML submit.
    (reml_inputs, _) = client.calls[0]
    assert blup_inputs["phenotypes"] == reml_inputs["phenotypes"]
    assert blup_inputs["fixedEffects"] == {
        "rows": 12,
        "cols": 2,
        "valuesRowMajor": reml_inputs["fixedEffects"]["valuesRowMajor"],
    }
    # Identity precision: the unchanged A = I no-pedigree policy.
    assert blup_inputs["relationshipInverse"] == {
        "rows": 3,
        "cols": 3,
        "valuesRowMajor": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
    assert blup_kwargs["reml_public_id"] == "01999999-0000-7000-8000-000000000001"
    assert "confounded" in blup_kwargs["assumptions"] or "replicates" in blup_kwargs["assumptions"]


async def test_blup_failure_is_explicit_not_defaulted():
    """A refused BLUP solve surfaces as an estimation failure; the REML
    variances are not silently converted into local EBVs."""
    from app.modules.breeding.services.reml_cell_client import RemlCellRejectedError

    client = _FakeClient(
        estimate=_estimate(),
        blup_error=RemlCellRejectedError(422, "invalid_input", "singular"),
    )
    failed = await _call(_structured_rows(), client)
    assert failed["error_kind"] == "estimation_failed"
    assert "BLUP" in failed["error"]
    assert "breeding_values" not in failed


async def test_blup_dimension_drift_fails_closed():
    """A BLUP solution whose length disagrees with the genotype count is
    rejected rather than misaligned positionally."""
    client = _FakeClient(estimate=_estimate(), blup=_blup((1.0, 2.0)))
    failed = await _call(_structured_rows(), client)
    assert "error" in failed
    assert "breeding_values" not in failed


def _pedigree_estimate():
    # Trio in topological order [G1, G2, G3=G1xG2]: Henderson-direct
    # inverse [[1.5,0.5,-1],[0.5,1.5,-1],[-1,-1,2]], canonical A
    # [[1,0,.5],[0,1,.5],[.5,.5,1]], zero inbreeding.
    return PedigreeEstimate(
        individuals=["G1", "G2", "G3"],
        a_inverse=[1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0],
        a_matrix=[1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0],
        inbreeding=[0.0, 0.0, 0.0],
        code="ped-abc",
        kernel_version="pedigree-1",
        inputs_digest="g" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000004",
    )


async def test_no_pedigree_marker_preserves_identity_path():
    """Zero parent links: the workflow records NO_PEDIGREE_AVAILABLE and
    continues under the explicit unrelated-founder assumption — marked,
    never silent. No pedigree job is submitted."""
    client = _FakeClient(estimate=_estimate(), blup=_blup(), pedigree=_pedigree_estimate())
    lineage = _FakeLineage(_no_pedigree())
    result = await _call(_structured_rows(), client, lineage)
    assert "error" not in result
    assert result["pedigree_source"] == "NO_PEDIGREE_AVAILABLE"
    assert result["pedigree_job"] is None
    assert client.pedigree_calls == []
    # Identity precision preserved verbatim for the no-pedigree path.
    (blup_inputs, _) = client.blup_calls[0]
    assert blup_inputs["relationshipInverse"]["valuesRowMajor"] == [
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
    ]
    # The REML submit carries the same explicit identity, no lineage.
    (reml_inputs, reml_kwargs) = client.calls[0]
    assert reml_inputs["relationship"]["valuesRowMajor"] == [
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
    ]
    assert reml_kwargs["source_refs"] == []
    assert result["variance_components"]["relationship_source"] == "NO_PEDIGREE_AVAILABLE"
    assert result["variance_components"]["relationship_job"] is None


async def test_pedigree_available_feeds_blup():
    """Parent links resolve via Rust authority: the pedigree job executes
    in the cell and its inverse reaches blup-mme in genotype order (not
    topo order)."""
    client = _FakeClient(
        estimate=_estimate(), blup=_blup(), pedigree=_pedigree_estimate()
    )
    lineage = _FakeLineage(_trio_pedigree())
    result = await _call(_structured_rows(), client, lineage)
    assert "error" not in result
    assert result["pedigree_source"] == "PEDIGREE_AVAILABLE"
    assert result["pedigree_job"]["method"] == "pedigree-relationship"
    assert result["pedigree_job"]["kernel_version"] == "pedigree-1"
    assert len(client.pedigree_calls) == 1
    assert lineage.calls == [["G1", "G2", "G3"]]
    (ped_inputs, ped_kwargs) = client.pedigree_calls[0]
    assert ped_inputs["kind"] == "pedigree-relationship"
    assert ped_inputs["individuals"] == ["G1", "G2", "G3"]
    assert "founder" in ped_kwargs["assumptions"]
    # The trio topo order here matches sorted genotype order; the
    # reorder path is pinned by the permutation test below.
    (blup_inputs, _) = client.blup_calls[0]
    assert blup_inputs["relationshipInverse"]["valuesRowMajor"] == [
        1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0,
    ]
    assert "pedigree-relationship job ped-abc" in _blup_assumptions_of(client)


async def test_pedigree_available_feeds_reml_with_same_a():
    """REML estimates under the pedigree relationship: the canonical A
    from the one pedigree job reaches reml-ai in genotype order (not
    topo order), and the REML job links the pedigree job lineage. This
    is the inconsistency regression: variances must no longer be
    estimated under A = I and applied under pedigree A."""
    client = _FakeClient(
        estimate=_estimate(), blup=_blup(), pedigree=_pedigree_estimate()
    )
    lineage = _FakeLineage(_trio_pedigree())
    result = await _call(_structured_rows(), client, lineage)
    assert "error" not in result
    (reml_inputs, reml_kwargs) = client.calls[0]
    # Canonical trio A, genotype order == topo order here.
    assert reml_inputs["relationship"] == {
        "rows": 3,
        "cols": 3,
        "valuesRowMajor": [1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0],
    }
    # Lineage: the REML job references the pedigree job that defined A.
    assert reml_kwargs["source_refs"] == ["01999999-0000-7000-8000-000000000004"]
    assert "pedigree-relationship job ped-abc" in reml_kwargs["assumptions"]
    # The same job result feeds BLUP: shared model, one computation.
    (blup_inputs, _) = client.blup_calls[0]
    assert blup_inputs["relationshipInverse"]["valuesRowMajor"] == [
        1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0,
    ]
    assert result["variance_components"]["relationship_source"] == "PEDIGREE_AVAILABLE"
    assert (
        result["variance_components"]["relationship_job"]["job_public_id"]
        == "01999999-0000-7000-8000-000000000004"
    )


def _blup_assumptions_of(client):
    (blup_inputs, blup_kwargs) = client.blup_calls[0]
    return blup_kwargs.get("assumptions", "")


async def test_canonical_order_consumed_verbatim_with_aligned_z():
    """Topological order differs from sorted genotype order: the service
    consumes the canonical Rust order directly (no permutation, no
    second ordering) and aligns Z to it — one mapping for the pedigree
    job, REML, and BLUP. Ancestor columns would stay zero; here all
    three are observed."""
    # Offspring sorts first alphabetically but last topologically; the
    # Rust authority returns this canonical order, mapped to names.
    rows = [
        _row("A0", "S1", 5.0), _row("A0", "S2", 5.5),
        _row("M1", "S1", 7.0), _row("M1", "S2", 7.5),
        _row("Z9", "S1", 6.0), _row("Z9", "S2", 6.5),
    ]
    lineage = _FakeLineage(
        AnalysisPedigree(
            status=PEDIGREE_AVAILABLE,
            individuals=("M1", "Z9", "A0"),
            sires=(None, None, "M1"),
            dams=(None, None, "Z9"),
            linked=("A0",),
            cross_refs=(None, None, "01999999-0000-7000-8000-000000000031"),
            observed=(True, True, True),
        )
    )
    # Distinct diagonal markers expose ordering errors exactly, in
    # both shipped matrices (inverse drives BLUP, canonical A drives REML).
    ped = PedigreeEstimate(
        individuals=["M1", "Z9", "A0"],
        a_inverse=[1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0],
        a_matrix=[11.0, 0.5, 0.25, 0.5, 22.0, 0.125, 0.25, 0.125, 33.0],
        inbreeding=[0.0, 0.0, 0.0],
        code="ped-perm",
        kernel_version="pedigree-1",
        inputs_digest="h" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000005",
    )
    blup_seen = {}
    reml_seen = {}

    class _BlupCatcher:
        async def estimate(self, inputs, **kwargs):
            reml_seen.update(inputs)
            reml_seen["__source_refs__"] = kwargs.get("source_refs")
            return _estimate()

        async def estimate_blup(self, inputs, **kwargs):
            blup_seen.update(inputs)
            return _blup()

        async def submit_pedigree(self, inputs, **kwargs):
            return ped

    result = await _call(rows, _BlupCatcher(), lineage)
    assert "error" not in result
    assert result["pedigree_source"] == "PEDIGREE_AVAILABLE"
    # Canonical order [M1, Z9, A0] flows through verbatim — not the
    # sorted genotype order [A0, M1, Z9].
    got = blup_seen["relationshipInverse"]["valuesRowMajor"]
    assert got == [1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0]
    assert reml_seen["relationship"]["valuesRowMajor"] == [
        11.0, 0.5, 0.25, 0.5, 22.0, 0.125, 0.25, 0.125, 33.0,
    ]
    assert reml_seen["__source_refs__"] == ["01999999-0000-7000-8000-000000000005"]
    # Z aligned to canonical positions: A0 rows -> column 2, M1 -> 0.
    z = reml_seen["randomEffects"]
    assert (z["rows"], z["cols"]) == (6, 3)
    assert z["valuesRowMajor"] == [
        0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
        1.0, 0.0, 0.0, 1.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
    ]
    by_id = {bv["individual_id"]: bv for bv in result["breeding_values"]}
    assert by_id["M1"]["ebv"] == pytest.approx(1.99)
    assert by_id["M1"]["observed"] is True


async def test_expanded_population_drives_z_and_ebvs():
    """Ancestor closure: the random-effect population grows beyond the
    observed genotypes. Z gains a zero column for the ancestor (no
    fabricated observations); the pedigree job, REML, and BLUP share
    the expanded ordering; EBVs cover all positions with observed
    flags; provenance records the expansion."""
    anc = "01999999-0000-7000-8000-000000000077"
    cross = "01999999-0000-7000-8000-000000000078"
    rows = [
        _row("G1", "S1", 13.2), _row("G1", "S1", 12.9),
        _row("G1", "S2", 13.1), _row("G1", "S2", 12.7),
        _row("G2", "S1", 10.3), _row("G2", "S1", 9.9),
        _row("G2", "S2", 10.1), _row("G2", "S2", 9.7),
    ]
    lineage = _FakeLineage(
        AnalysisPedigree(
            status=PEDIGREE_AVAILABLE,
            individuals=("G1", anc, "G2"),
            sires=(None, None, "G1"),
            dams=(None, None, anc),
            linked=("G2",),
            cross_refs=(None, None, cross),
            observed=(True, False, True),
        )
    )
    ped = PedigreeEstimate(
        individuals=["G1", anc, "G2"],
        a_inverse=[1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0],
        a_matrix=[1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0],
        inbreeding=[0.0, 0.0, 0.0],
        code="ped-exp",
        kernel_version="pedigree-1",
        inputs_digest="i" * 64,
        replayed=False,
        public_id="01999999-0000-7000-8000-000000000079",
    )
    seen = {}

    class _Catcher:
        async def estimate(self, inputs, **kwargs):
            seen["reml"] = inputs
            return _estimate()

        async def estimate_blup(self, inputs, **kwargs):
            seen["blup"] = inputs
            return _blup()

        async def submit_pedigree(self, inputs, **kwargs):
            seen["ped_inputs"] = inputs
            seen["ped_assumptions"] = kwargs.get("assumptions", "")
            return ped

    result = await _call(rows, _Catcher(), lineage)
    assert "error" not in result
    assert result["pedigree_source"] == "PEDIGREE_AVAILABLE"
    # Pedigree job submitted over the expanded population (ancestor kept
    # as its public-id string).
    assert seen["ped_inputs"]["individuals"] == ["G1", anc, "G2"]
    assert seen["ped_inputs"]["dams"] == [None, None, anc]
    assert "ancestor closure" in seen["ped_assumptions"]
    assert "3 individuals" in seen["ped_assumptions"]
    # REML consumes canonical A over q=3, shared with BLUP's A^-1.
    assert seen["reml"]["relationship"]["valuesRowMajor"] == [
        1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0,
    ]
    assert seen["blup"]["relationshipInverse"]["valuesRowMajor"] == [
        1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0,
    ]
    # Z is 8x3: observed genotypes one-hot in canonical positions, the
    # ancestor column (index 1) zero across all rows.
    z = seen["reml"]["randomEffects"]
    assert (z["rows"], z["cols"]) == (8, 3)
    flat = z["valuesRowMajor"]
    assert [flat[r * 3 + 1] for r in range(8)] == [0.0] * 8
    assert [flat[r * 3 + 0] for r in range(4)] == [1.0] * 4
    assert [flat[r * 3 + 2] for r in range(4, 8)] == [1.0] * 4
    # EBVs cover the expanded population with observed flags.
    by_id = {bv["individual_id"]: bv for bv in result["breeding_values"]}
    assert set(by_id) == {"G1", "G2", anc}
    assert by_id["G1"]["observed"] is True
    assert by_id[anc]["observed"] is False
    assert by_id[anc]["ebv"] == pytest.approx(-0.01)
    # Authoritative PEV/reliability ride along per position, including
    # the ancestor (no zero-reliability fabrication for unobserved).
    assert by_id[anc]["pev"] == pytest.approx(0.05)
    assert by_id[anc]["reliability"] == pytest.approx(0.85)
    assert by_id[anc]["reliability_status"] == "DEFINED"
    # Ranking stays by EBV across the whole expanded population.
    ranks = sorted((bv["rank"], bv["individual_id"]) for bv in result["breeding_values"])
    assert [name for _, name in ranks] == ["G1", anc, "G2"]
    # Provenance records the expansion explicitly.
    job = result["pedigree_job"]
    assert job["individuals"] == 3
    assert job["requested_individuals"] == 2
    assert job["ancestor_individuals"] == 1
    assert result["variance_components"]["pedigree_population"] == 3


async def test_expanded_population_over_budget_is_invalid():
    """An expanded pedigree beyond the downstream compute cap fails as
    invalid before any scientific job is submitted — never truncated.
    (The input builder fires first at the same bound; the service check
    stands as drift armor. Either layer keeps the invariant.)"""
    names = tuple(f"G{i:03d}" for i in range(201))
    lineage = _FakeLineage(
        AnalysisPedigree(
            status=PEDIGREE_AVAILABLE,
            individuals=names,
            sires=(None,) * 201,
            dams=(None,) * 201,
            linked=(),
            cross_refs=(None,) * 201,
            observed=(True,) * 201,
        )
    )
    rows = [_row(f"G{i:03d}", "S1", float(5 + i % 7)) for i in range(201)]
    rows += [_row(f"G{i:03d}", "S2", float(6 + i % 5)) for i in range(201)]
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    failed = await _call(rows, client, lineage)
    assert failed["error_kind"] == "invalid"
    assert client.calls == []
    assert client.blup_calls == []
    assert client.pedigree_calls == []
    assert "breeding_values" not in failed


async def test_pedigree_cycle_fails_without_fallback():
    """Malformed Rust lineage fails explicitly as invalid: no REML
    submit, no blup-mme submit, no silent identity precision."""
    client = _FakeClient(
        estimate=_estimate(), blup=_blup(), pedigree=_pedigree_estimate()
    )
    lineage = _FakeLineage(error=RustLineageError("invalid pedigree lineage (invalid_input): parent cycle"))
    rows = [_row("A", "S1", 5.0), _row("B", "S1", 6.0), _row("A", "S2", 5.5)]
    failed = await _call(rows, client, lineage)
    assert failed["error_kind"] == "invalid"
    assert "cycle" in failed["error"].lower()
    assert client.blup_calls == []
    assert client.pedigree_calls == []
    # The pedigree resolves before REML: no variance estimation runs.
    assert client.calls == []
    assert "breeding_values" not in failed


async def test_pedigree_lineage_denied_maps_to_cell_denied():
    """A 401/403 from the Rust lineage cells surfaces as cell_denied:
    authorization failure is distinct from no-pedigree and from invalid
    pedigree."""
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    lineage = _FakeLineage(
        error=RustLineageDeniedError(403, "tenant_scope", "foreign tenant")
    )
    failed = await _call(_structured_rows(), client, lineage)
    assert failed["error_kind"] == "cell_denied"
    assert "tenant_scope" in failed["error"]
    assert client.calls == []
    assert client.blup_calls == []
    assert "breeding_values" not in failed


async def test_pedigree_lineage_transport_maps_to_cell_unavailable():
    """An unreachable Rust lineage cell surfaces as cell_unavailable."""
    client = _FakeClient(estimate=_estimate(), blup=_blup())
    lineage = _FakeLineage(error=RustLineageTransportError("refused"))
    failed = await _call(_structured_rows(), client, lineage)
    assert failed["error_kind"] == "cell_unavailable"
    assert client.calls == []
    assert "breeding_values" not in failed


async def test_pedigree_cell_refusal_fails_without_fallback():
    """A refused pedigree job surfaces as an estimation failure: the
    workflow must not rebuild identity precision behind the caller."""
    from app.modules.breeding.services.reml_cell_client import RemlCellRejectedError

    client = _FakeClient(
        estimate=_estimate(),
        blup=_blup(),
        pedigree_error=RemlCellRejectedError(422, "invalid_input", "cycle? no: topo"),
    )
    lineage = _FakeLineage(_trio_pedigree())
    failed = await _call(_structured_rows(), client, lineage)
    assert failed["error_kind"] == "estimation_failed"
    assert "Pedigree" in failed["error"]
    assert client.blup_calls == []
    assert client.calls == []
    assert "breeding_values" not in failed


async def test_migrated_path_never_imports_legacy_pedigree_resolver():
    """Retirement regression (§20): the migrated workflow must not call
    the retired Python pedigree resolver. Poison the legacy module so
    any import or call explodes; the workflow still succeeds through
    Rust lineage + the compute cell."""
    poisoned = ModuleType("app.modules.breeding.services.pedigree_lineage")
    poisoned.__path__ = []

    def _explode(*args, **kwargs):
        raise AssertionError("legacy pedigree resolver executed on the migrated path")

    poisoned.resolve_analysis_pedigree = _explode
    poisoned.NO_PEDIGREE = "POISONED"
    poisoned.PEDIGREE_AVAILABLE = "POISONED"
    poisoned.PedigreeLineageError = AssertionError

    client = _FakeClient(estimate=_estimate(), blup=_blup(), pedigree=_pedigree_estimate())
    lineage = _FakeLineage(_trio_pedigree())
    old = sys.modules.get("app.modules.breeding.services.pedigree_lineage")
    sys.modules["app.modules.breeding.services.pedigree_lineage"] = poisoned
    try:
        result = await _call(_structured_rows(), client, lineage)
    finally:
        if old is None:
            del sys.modules["app.modules.breeding.services.pedigree_lineage"]
        else:
            sys.modules["app.modules.breeding.services.pedigree_lineage"] = old
    assert "error" not in result
    assert result["pedigree_source"] == "PEDIGREE_AVAILABLE"
    assert len(result["breeding_values"]) == 3
