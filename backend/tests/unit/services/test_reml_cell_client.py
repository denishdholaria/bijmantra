"""Unit tests for the compute-cell reml-ai client.

No network, no database: httpx MockTransport stands in for the gateway.
"""

import json

import httpx
import pytest

from app.modules.breeding.services.reml_cell_client import (
    KERNEL_VERSION,
    METHOD,
    RemlCellClient,
    RemlCellError,
    RemlCellRejectedError,
    RemlCellTransportError,
    build_reml_inputs,
    intent_identity,
)


def _inputs(a=None):
    y = [13.2, 10.9, 9.3, 10.8, 9.1, 6.7]
    x = [[1.0, 0.0], [1.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
    z = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ]
    if a is None:
        a = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    return build_reml_inputs(y, x, z, a)


def _job_body(**overrides):
    body = {
        "publicId": "01999999-0000-7000-8000-000000000001",
        "code": "reml-abc123",
        "method": METHOD,
        "kernelVersion": KERNEL_VERSION,
        "inputsDigest": "a" * 64,
        "inputs": {},
        "result": {
            "varA": 2.5,
            "varE": 0.05,
            "heritability": 2.5 / 2.55,
            "converged": True,
            "iterations": 12,
            "boundarySolution": False,
            "boundaryKktScore": 0.0,
        },
        "sourceRefs": [],
        "assumptions": "test",
        "tolerance": "rel 1e-9 abs 1e-12",
        "replayed": False,
    }
    body.update(overrides)
    return body


def _client(handler, **kwargs):
    transport = httpx.MockTransport(handler)
    http = httpx.AsyncClient(transport=transport)
    params = {"base_url": "http://cell:8086", "tenant_id": "org.7", "actor_id": "user.9"}
    params.update(kwargs)
    return RemlCellClient(http_client=http, **params)


def test_build_inputs_shape_and_identity_relationship():
    inputs = _inputs()
    assert inputs["kind"] == METHOD
    assert inputs["phenotypes"] == [13.2, 10.9, 9.3, 10.8, 9.1, 6.7]
    assert inputs["fixedEffects"] == {
        "rows": 6,
        "cols": 2,
        "valuesRowMajor": [1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0],
    }
    assert inputs["relationship"] == {
        "rows": 3,
        "cols": 3,
        "valuesRowMajor": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }


def test_build_inputs_carries_pedigree_a_by_value():
    # The pedigree-backed relationship rides the inputs verbatim: the
    # builder performs no mathematics, and the matrix enters the intent
    # digest, so a pedigree edit always yields a new scientific identity.
    trio_a = [[1.0, 0.0, 0.5], [0.0, 1.0, 0.5], [0.5, 0.5, 1.0]]
    inputs = _inputs(a=trio_a)
    assert inputs["relationship"] == {
        "rows": 3,
        "cols": 3,
        "valuesRowMajor": [1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0],
    }
    assert intent_identity(METHOD, inputs) != intent_identity(METHOD, _inputs())


def test_build_inputs_rejects_bad_data():
    ident = [[1.0]]
    with pytest.raises(RemlCellError):
        build_reml_inputs([], [], [], [])
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0, float("nan")], [[1.0], [1.0]], [[1.0], [1.0]], ident)
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0, float("inf")], [[1.0], [1.0]], [[1.0], [1.0]], ident)
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0, 2.0], [[1.0]], [[1.0], [1.0]], ident)
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0, 2.0], [[1.0], [1.0, 0.0]], [[1.0], [1.0]], ident)
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0] * 1001, [[1.0]] * 1001, [[1.0]] * 1001, ident)
    # Relationship matrix must be square over the groups ...
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0], [[1.0]], [[1.0]], [[1.0, 0.0], [0.0, 1.0]])
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0], [[1.0]], [[1.0]], [[1.0, 0.0]])
    # ... finite ...
    with pytest.raises(RemlCellError):
        build_reml_inputs([1.0], [[1.0]], [[1.0]], [[float("nan")]])
    # ... and the identity stays an explicit caller choice, not a default.
    with pytest.raises(TypeError):
        build_reml_inputs([1.0], [[1.0]], [[1.0]])


def test_intent_identity_is_deterministic_and_cell_safe():
    code1, key1 = intent_identity(METHOD, _inputs())
    code2, key2 = intent_identity(METHOD, _inputs())
    assert (code1, key1) == (code2, key2)
    assert code1.startswith("reml-")
    assert 8 <= len(key1) <= 128
    allowed = set("abcdefghijklmnopqrstuvwxyz0123456789-_")
    assert set(code1) <= allowed | set("ABCDEFGHIJKLMNOPQRSTUVWXYZ.")
    assert set(key1) <= set("abcdefghijklmnopqrstuvwxyz0123456789-")
    other = dict(_inputs())
    other["tolerance"] = 1e-6
    assert intent_identity(METHOD, other) != (code1, key1)


async def test_estimate_happy_path_and_headers():
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        seen["headers"] = dict(request.headers)
        seen["body"] = json.loads(request.content)
        return httpx.Response(200, json=_job_body())

    client = _client(handler, authorization="Bearer tok")
    estimate = await client.estimate(
        _inputs(), assumptions="model V", init_var_a=1.0, init_var_e=1.0
    )
    assert estimate.var_a == 2.5
    assert estimate.var_e == 0.05
    assert estimate.heritability == pytest.approx(2.5 / 2.55)
    assert estimate.iterations == 12
    assert estimate.converged is True
    assert estimate.boundary_solution is False
    assert estimate.boundary_kkt_score == 0.0
    assert estimate.inputs_digest == "a" * 64
    assert estimate.replayed is False
    assert seen["headers"]["x-tenant-id"] == "org.7"
    assert seen["headers"]["x-actor-id"] == "user.9"
    assert seen["headers"]["authorization"] == "Bearer tok"
    body = seen["body"]
    assert body["method"] == METHOD
    assert body["inputs"]["kind"] == METHOD
    assert body["inputs"]["initVarA"] == 1.0
    assert body["inputs"]["tolerance"] == 1e-8
    assert body["inputs"]["maxIterations"] == 100
    assert body["sourceRefs"] == []
    assert body["assumptions"] == "model V"


async def test_estimate_carries_lineage_source_refs():
    seen = {}
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        seen["body"] = json.loads(request.content)
        return httpx.Response(200, json=_job_body())

    client = _client(handler)
    await client.estimate(
        _inputs(),
        assumptions="model V",
        init_var_a=1.0,
        init_var_e=1.0,
        source_refs=["01999999-0000-7000-8000-000000000007"],
    )
    assert seen["body"]["sourceRefs"] == ["01999999-0000-7000-8000-000000000007"]
    # A broken lineage link fails before any network touch.
    with pytest.raises(RemlCellError):
        await client.estimate(
            _inputs(),
            assumptions="model V",
            init_var_a=1.0,
            init_var_e=1.0,
            source_refs=["   "],
        )
    assert len(calls) == 1


async def test_estimate_rejection_is_explicit():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            422, json={"success": False, "error": {"code": "invalid_input", "message": "no"}}
        )

    with pytest.raises(RemlCellRejectedError) as exc_info:
        await _client(handler).estimate(
            _inputs(), assumptions="model V", init_var_a=1.0, init_var_e=1.0
        )
    assert exc_info.value.status == 422
    assert exc_info.value.code == "invalid_input"


async def test_estimate_transport_failure_is_explicit():
    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("refused")

    with pytest.raises(RemlCellTransportError):
        await _client(handler).estimate(
            _inputs(), assumptions="model V", init_var_a=1.0, init_var_e=1.0
        )


@pytest.mark.parametrize(
    "mutate",
    [
        lambda b: b.update(method="gblup"),
        lambda b: b.update(kernelVersion="reml-99"),
        lambda b: b.update(result={**b["result"], "converged": False}),
        lambda b: b.update(result={**b["result"], "varA": float("inf")}),
        lambda b: b.update(result={"varA": 1.0}),
        lambda b: b.update(inputsDigest="short"),
        lambda b: b.update(result={**b["result"], "heritability": 1.5}),
        # Negative variance is unrepresentable: never clipped, never parsed.
        lambda b: b.update(result={**b["result"], "varA": -0.5}),
        # Boundary marking must be present and strictly boolean ...
        lambda b: b["result"].pop("boundarySolution"),
        lambda b: b.update(result={**b["result"], "boundarySolution": 1}),
        # ... and must agree with the estimate: exact zero iff boundary.
        lambda b: b.update(result={**b["result"], "varA": 0.0}),
        lambda b: b.update(
            result={
                **b["result"],
                "varA": 0.0,
                "heritability": 0.0,
                "boundarySolution": True,
                "boundaryKktScore": float("nan"),
            }
        ),
    ],
)
async def test_estimate_off_contract_replies_fail_closed(mutate):
    body = _job_body()
    mutate(body)

    def handler(request: httpx.Request) -> httpx.Response:
        # inf is not valid JSON; encode non-finite through a raw payload
        raw = json.dumps(body, allow_nan=True)
        return httpx.Response(200, content=raw, headers={"content-type": "application/json"})

    with pytest.raises(RemlCellTransportError):
        await _client(handler).estimate(
            _inputs(), assumptions="model V", init_var_a=1.0, init_var_e=1.0
        )


async def test_estimate_validates_controls_before_network():
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json=_job_body())

    client = _client(handler)
    with pytest.raises(RemlCellError):
        await client.estimate(_inputs(), assumptions="  ", init_var_a=1.0, init_var_e=1.0)
    with pytest.raises(RemlCellError):
        await client.estimate(_inputs(), assumptions="m", init_var_a=0.0, init_var_e=1.0)
    with pytest.raises(RemlCellError):
        await client.estimate(
            _inputs(), assumptions="m", init_var_a=1.0, init_var_e=1.0, max_iterations=0
        )
    assert calls == []


async def test_estimate_boundary_parses_explicitly():
    """A KKT-certified boundary optimum (exact zero, marked) parses into
    an estimate the service may consume as h2 = 0 — not a failure."""

    def handler(request: httpx.Request) -> httpx.Response:
        body = _job_body(
            result={
                "varA": 0.0,
                "varE": 1644416.84,
                "heritability": 0.0,
                "converged": True,
                "iterations": 44,
                "boundarySolution": True,
                "boundaryKktScore": -2.52,
            }
        )
        return httpx.Response(200, json=body)

    estimate = await _client(handler).estimate(
        _inputs(), assumptions="model V", init_var_a=1.0, init_var_e=1.0
    )
    assert estimate.var_a == 0.0
    assert estimate.var_e == pytest.approx(1644416.84)
    assert estimate.heritability == 0.0
    assert estimate.converged is True
    assert estimate.boundary_solution is True
    assert estimate.boundary_kkt_score == pytest.approx(-2.52)


def _blup_inputs():
    from app.modules.breeding.services.reml_cell_client import build_blup_inputs

    return build_blup_inputs(
        [3.0, 1.0],
        [[1.0], [1.0]],
        [[1.0, 0.0], [0.0, 1.0]],
        [[1.0, 0.0], [0.0, 1.0]],
        [1.0, 1.0],
        1.0,
        1.0,
    )


def _blup_body(**overrides):
    body = {
        "publicId": "01999999-0000-7000-8000-000000000009",
        "code": "blup-abc123",
        "method": "blup-mme",
        "kernelVersion": "blup-1",
        "inputsDigest": "b" * 64,
        "inputs": {},
        "result": {
            "beta": [2.0],
            "breedingValues": [0.5, -0.5],
            "predictionErrorVariance": [0.75, 0.75],
            "reliability": [0.25, 0.25],
            "reliabilityStatus": "DEFINED",
            "boundarySolution": False,
        },
        "sourceRefs": ["01999999-0000-7000-8000-000000000001"],
        "assumptions": "test mme",
        "tolerance": "rel 1e-9 abs 1e-12",
        "replayed": False,
    }
    body.update(overrides)
    return body


def test_build_blup_inputs_shape_and_variance_rules():
    from app.modules.breeding.services.reml_cell_client import (
        ComputeCellError,
        build_blup_inputs,
    )

    inputs = _blup_inputs()
    assert inputs["kind"] == "blup-mme"
    assert inputs["varA"] == 1.0 and inputs["varE"] == 1.0
    assert inputs["relationshipInverse"]["valuesRowMajor"] == [1.0, 0.0, 0.0, 1.0]
    assert inputs["aDiagonal"] == [1.0, 1.0]
    # Boundary zero additive passes construction (the cell decides it).
    assert build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                             [[1.0, 0.0], [0.0, 1.0]], [1.0, 1.0], 0.0, 1.0)["varA"] == 0.0
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, 1.0], -0.5, 1.0)
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, 1.0], 1.0, 0.0)
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, float("nan")], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, 1.0], 1.0, 1.0)
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, 1.0], 1.0, 1.0)
    # Relationship diagonal must match the groups, be finite, positive.
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0], 1.0, 1.0)
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, float("nan")], 1.0, 1.0)
    with pytest.raises(ComputeCellError):
        build_blup_inputs([3.0, 1.0], [[1.0], [1.0]], [[1.0, 0.0], [0.0, 1.0]],
                          [[1.0, 0.0], [0.0, 1.0]], [1.0, 0.0], 1.0, 1.0)


def test_blup_intent_identity_joins_upstream_lineage():
    from app.modules.breeding.services.reml_cell_client import (
        ComputeCellError,
        blup_intent_identity,
    )

    code1, key1 = blup_intent_identity("blup-mme", _blup_inputs(), "reml-job-1")
    assert code1.startswith("blup-")
    assert code1 == blup_intent_identity("blup-mme", _blup_inputs(), "reml-job-1")[0]
    # Same variances, different upstream REML job: distinct BLUP jobs.
    assert blup_intent_identity("blup-mme", _blup_inputs(), "reml-job-2")[0] != code1
    with pytest.raises(ComputeCellError):
        blup_intent_identity("blup-mme", _blup_inputs(), "  ")


async def test_estimate_blup_happy_path_and_lineage_headers():
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        seen["body"] = json.loads(request.content)
        return httpx.Response(200, json=_blup_body())

    estimate = await _client(handler).estimate_blup(
        _blup_inputs(),
        assumptions="mme model",
        reml_public_id="01999999-0000-7000-8000-000000000001",
    )
    assert estimate.beta == [2.0]
    assert estimate.breeding_values == [0.5, -0.5]
    assert estimate.pev == [0.75, 0.75]
    assert estimate.reliability == [0.25, 0.25]
    assert estimate.reliability_status == "DEFINED"
    assert estimate.boundary_solution is False
    assert estimate.inputs_digest == "b" * 64
    assert estimate.public_id == "01999999-0000-7000-8000-000000000009"
    body = seen["body"]
    assert body["method"] == "blup-mme"
    assert body["inputs"]["kind"] == "blup-mme"
    assert body["sourceRefs"] == ["01999999-0000-7000-8000-000000000001"]
    assert body["assumptions"] == "mme model"


async def test_estimate_blup_boundary_parses_explicitly():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            200,
            json=_blup_body(
                result={"beta": [2.0], "breedingValues": [0.0, 0.0],
                        "predictionErrorVariance": [0.0, 0.0],
                        "reliability": [None, None],
                        "reliabilityStatus": "UNDEFINED_ZERO_GENETIC_VARIANCE",
                        "boundarySolution": True}
            ),
        )

    estimate = await _client(handler).estimate_blup(
        _blup_inputs(), assumptions="mme model", reml_public_id="reml-job-1"
    )
    assert estimate.breeding_values == [0.0, 0.0]
    assert estimate.pev == [0.0, 0.0]
    assert estimate.reliability == [None, None]
    assert estimate.reliability_status == "UNDEFINED_ZERO_GENETIC_VARIANCE"
    assert estimate.boundary_solution is True


@pytest.mark.parametrize(
    "mutate",
    [
        lambda b: b.update(method="gblup"),
        lambda b: b.update(kernelVersion="blup-99"),
        lambda b: b.update(result={"beta": [2.0]}),
        lambda b: b.update(result={**b["result"], "breedingValues": [0.5, float("inf")]}),
        lambda b: b.update(result={**b["result"], "boundarySolution": "yes"}),
        # Boundary flag with a non-zero solution is contract drift.
        lambda b: b.update(result={**b["result"], "boundarySolution": True}),
        lambda b: b.update(inputsDigest="short"),
        # PEV/reliability drift: missing, misshaped, or inconsistent.
        lambda b: b.update(result={k: v for k, v in b["result"].items()
                                   if k != "predictionErrorVariance"}),
        lambda b: b.update(result={**b["result"], "predictionErrorVariance": [0.75]}),
        lambda b: b.update(result={**b["result"], "reliability": [0.25]}),
        lambda b: b.update(result={**b["result"], "reliability": ["high", "low"]}),
        lambda b: b.update(result={**b["result"], "reliabilityStatus": "MAYBE"}),
        # Boundary marking must agree with the reliability status.
        lambda b: b.update(result={**b["result"], "reliabilityStatus": "UNDEFINED_ZERO_GENETIC_VARIANCE"}),
        lambda b: b.update(result={**b["result"], "reliability": [None, 0.25]}),
    ],
)
async def test_estimate_blup_off_contract_fails_closed(mutate):
    from app.modules.breeding.services.reml_cell_client import ComputeCellTransportError

    body = _blup_body()
    mutate(body)

    def handler(request: httpx.Request) -> httpx.Response:
        raw = json.dumps(body, allow_nan=True)
        return httpx.Response(200, content=raw, headers={"content-type": "application/json"})

    with pytest.raises(ComputeCellTransportError):
        await _client(handler).estimate_blup(
            _blup_inputs(), assumptions="mme model", reml_public_id="reml-job-1"
        )


def _ped_inputs():
    from app.modules.breeding.services.reml_cell_client import build_pedigree_inputs

    return build_pedigree_inputs(
        ["P1", "P2", "C"],
        [None, None, "P1"],
        [None, None, "P2"],
    )


def _ped_body(**overrides):
    body = {
        "publicId": "01999999-0000-7000-8000-000000000007",
        "code": "ped-abc123",
        "method": "pedigree-relationship",
        "kernelVersion": "pedigree-1",
        "inputsDigest": "c" * 64,
        "inputs": {"individuals": ["P1", "P2", "C"]},
        "result": {
            "relationshipInverse": {
                "rows": 3, "cols": 3,
                "valuesRowMajor": [1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0],
            },
            "relationship": {
                "rows": 3, "cols": 3,
                "valuesRowMajor": [1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0],
            },
            "inbreeding": [0.0, 0.0, 0.0],
        },
        "sourceRefs": [],
        "assumptions": "test pedigree",
        "tolerance": "rel 1e-9 abs 1e-12",
        "replayed": False,
    }
    body.update(overrides)
    return body


def test_build_pedigree_inputs_shape_and_rules():
    from app.modules.breeding.services.reml_cell_client import (
        ComputeCellError,
        build_pedigree_inputs,
    )

    inputs = _ped_inputs()
    assert inputs["kind"] == "pedigree-relationship"
    assert inputs["individuals"] == ["P1", "P2", "C"]
    assert inputs["sires"] == [None, None, "P1"]
    with pytest.raises(ComputeCellError):
        build_pedigree_inputs([], [], [])
    with pytest.raises(ComputeCellError):
        build_pedigree_inputs(["A", "A"], [None, None], [None, None])
    with pytest.raises(ComputeCellError):
        build_pedigree_inputs(["A"], [None], [None, None])
    with pytest.raises(ComputeCellError):
        build_pedigree_inputs([""], [None], [None])
    with pytest.raises(ComputeCellError):
        build_pedigree_inputs(["A"], ["GHOST"], [None])
    with pytest.raises(ComputeCellError):
        big = [f"I{i}" for i in range(201)]
        build_pedigree_inputs(big, [None] * 201, [None] * 201)


def test_pedigree_intent_identity_is_deterministic():
    from app.modules.breeding.services.reml_cell_client import pedigree_intent_identity

    code1, key1 = pedigree_intent_identity("pedigree-relationship", _ped_inputs())
    assert code1.startswith("ped-")
    assert (code1, key1) == pedigree_intent_identity("pedigree-relationship", _ped_inputs())
    edited = dict(_ped_inputs())
    edited["dams"] = [None, None, None]
    assert pedigree_intent_identity("pedigree-relationship", edited)[0] != code1


def test_expanded_pedigree_changes_scientific_identity():
    """Ancestor closure changes intent: same observations, trio A vs the
    same trio plus one ancestor (4x4 A) must never share a REML identity,
    and the expanded pedigree job itself must differ from the trio job.
    """
    from app.modules.breeding.services.reml_cell_client import (
        build_pedigree_inputs,
        pedigree_intent_identity,
    )

    trio_a = [[1.0, 0.0, 0.5], [0.0, 1.0, 0.5], [0.5, 0.5, 1.0]]
    trio = _inputs(a=trio_a)
    assert intent_identity(METHOD, trio) == intent_identity(METHOD, _inputs(a=trio_a))
    # Same observations, trio A vs trio-plus-ancestor A: the 4x4 input is
    # built literally (the builder would reject a 3-column Z against a
    # 4x4 relationship — that shape check is covered elsewhere).
    expanded_a = [
        [1.0, 0.0, 0.0, 0.5],
        [0.0, 1.0, 0.0, 0.5],
        [0.0, 0.0, 1.0, 0.0],
        [0.5, 0.5, 0.0, 1.0],
    ]
    expanded_inputs = {
        "kind": METHOD,
        "phenotypes": trio["phenotypes"],
        "fixedEffects": trio["fixedEffects"],
        "randomEffects": trio["randomEffects"],
        "relationship": {
            "rows": 4,
            "cols": 4,
            "valuesRowMajor": [v for row in expanded_a for v in row],
        },
    }
    assert intent_identity(METHOD, trio) != intent_identity(METHOD, expanded_inputs)
    ped_trio = pedigree_intent_identity("pedigree-relationship", _ped_inputs())
    ped_expanded = pedigree_intent_identity(
        "pedigree-relationship",
        build_pedigree_inputs(
            ["GP", "P1", "P2", "C"],
            [None, None, None, "P1"],
            [None, None, None, "P2"],
        ),
    )
    assert ped_trio != ped_expanded


async def test_submit_pedigree_happy_path():
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        seen["body"] = json.loads(request.content)
        return httpx.Response(200, json=_ped_body())

    estimate = await _client(handler).submit_pedigree(
        _ped_inputs(), assumptions="founder convention"
    )
    assert estimate.individuals == ["P1", "P2", "C"]
    assert estimate.a_inverse == [1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0]
    assert estimate.a_matrix == [1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0]
    assert estimate.inbreeding == [0.0, 0.0, 0.0]
    assert estimate.public_id == "01999999-0000-7000-8000-000000000007"
    body = seen["body"]
    assert body["method"] == "pedigree-relationship"
    assert body["inputs"]["kind"] == "pedigree-relationship"
    assert body["sourceRefs"] == []
    assert body["assumptions"] == "founder convention"


@pytest.mark.parametrize(
    "mutate",
    [
        lambda b: b.update(method="blup-mme"),
        lambda b: b.update(kernelVersion="pedigree-99"),
        lambda b: b.update(result={"relationshipInverse": {}}),
        lambda b: b.update(result={**b["result"], "inbreeding": [0.0]}),
        lambda b: b.update(result={**b["result"], "inbreeding": [-0.5, 0.0, 0.0]}),
        # A stored job predating the canonical A representation is stale:
        # explicit failure, never an identity fallback.
        lambda b: b.update(
            result={k: v for k, v in b["result"].items() if k != "relationship"}
        ),
        lambda b: b.update(
            result={**b["result"], "relationship": {"rows": 2, "cols": 2,
                    "valuesRowMajor": [1.0, 0.0, 0.0, 1.0]}}
        ),
        lambda b: b.update(inputsDigest="short"),
    ],
)
async def test_submit_pedigree_off_contract_fails_closed(mutate):
    from app.modules.breeding.services.reml_cell_client import ComputeCellTransportError

    body = _ped_body()
    mutate(body)

    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json=body)

    with pytest.raises(ComputeCellTransportError):
        await _client(handler).submit_pedigree(
            _ped_inputs(), assumptions="founder convention"
        )


async def test_submit_pedigree_rejection_is_explicit():
    from app.modules.breeding.services.reml_cell_client import ComputeCellRejectedError

    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            422, json={"success": False, "error": {"code": "invalid_input", "message": "cycle"}}
        )

    with pytest.raises(ComputeCellRejectedError) as exc_info:
        await _client(handler).submit_pedigree(
            _ped_inputs(), assumptions="founder convention"
        )
    assert exc_info.value.status == 422
