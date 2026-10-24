"""Unit tests for the Rust pedigree-lineage client.

No network, no database: httpx MockTransport stands in for the two
Rust gateways. What is real: contract encoding, identity mapping,
shape validation, and error mapping. The client performs no pedigree
mathematics and no ordering — a structural guarantee of the module,
pinned here by asserting verbatim passthrough of Rust triples.
"""

import httpx
import pytest

from app.modules.breeding.services.rust_lineage_client import (
    NO_PEDIGREE,
    PEDIGREE_AVAILABLE,
    RUST_AVAILABLE,
    RustLineageClient,
    RustLineageDeniedError,
    RustLineageError,
    RustLineageTransportError,
)

F1 = "01999999-0000-7000-8000-000000000001"
F2 = "01999999-0000-7000-8000-000000000002"
KID = "01999999-0000-7000-8000-000000000021"
CROSS = "01999999-0000-7000-8000-000000000031"


def _client(handler, **kwargs):
    transport = httpx.MockTransport(handler)
    http = httpx.AsyncClient(transport=transport)
    params = {
        "breeding_base_url": "http://cell:8087",
        "germplasm_base_url": "http://cell:8082",
        "tenant_id": "org.7",
        "actor_id": "user.9",
        "http_client": http,
    }
    params.update(kwargs)
    return RustLineageClient(**params)


def _accession(number="G1"):
    return {
        "publicId": "01999999-0000-7000-8000-000000000041",
        "accessionNumber": number,
    }


def _lineage_body():
    return {
        "status": "AVAILABLE",
        "individuals": [F1, F2, KID],
        "sires": [None, None, F1],
        "dams": [None, None, F2],
        "crossRefs": [None, None, CROSS],
        "observed": [True, True, True],
    }


async def test_lookup_hit_and_miss():
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        seen["url"] = str(request.url)
        seen["headers"] = dict(request.headers)
        if "G1" in str(request.url):
            return httpx.Response(200, json=_accession("G1"))
        return httpx.Response(404, json={"success": False})

    client = _client(handler)
    assert await client.accession_id_for_number("G1") == "01999999-0000-7000-8000-000000000041"
    assert await client.accession_id_for_number("GHOST") is None
    assert seen["headers"]["x-tenant-id"] == "org.7"
    assert seen["headers"]["x-actor-id"] == "user.9"


async def test_lookup_skips_non_number_keys_without_network():
    # Observation labels may carry display characters (spaces) no
    # accession number can hold under the frozen contract: the answer
    # is definitionally absent, so no request is made at all.
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json=_accession("G1"))

    client = _client(handler)
    assert await client.accession_id_for_number("Samba Mahsuri") is None
    assert await client.accession_id_for_number("a/b") is None
    assert await client.accession_id_for_number("x" * 129) is None
    assert calls == []


async def test_lookup_denied_and_off_contract():
    def denied(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            403, json={"success": False, "error": {"code": "tenant_scope", "message": "no"}}
        )

    with pytest.raises(RustLineageDeniedError) as exc_info:
        await _client(denied).accession_id_for_number("G1")
    assert exc_info.value.status == 403

    def broken(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"noPublicId": True})

    with pytest.raises(RustLineageTransportError):
        await _client(broken).accession_id_for_number("G1")

    with pytest.raises(RustLineageError):
        await _client(broken).accession_id_for_number("  ")


async def test_resolve_parses_trio_verbatim():
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        import json as _json

        seen["body"] = _json.loads(request.content)
        return httpx.Response(200, json=_lineage_body())

    lineage = await _client(handler).resolve_lineage([F1, F2, KID])
    assert lineage.status == RUST_AVAILABLE
    assert lineage.individuals == (F1, F2, KID)
    assert lineage.sires == (None, None, F1)
    assert lineage.dams == (None, None, F2)
    assert lineage.cross_refs == (None, None, CROSS)
    assert seen["body"] == {"individuals": [F1, F2, KID]}


async def test_resolve_no_pedigree_is_empty():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            200,
            json={"status": "NO_PEDIGREE_AVAILABLE", "individuals": [], "sires": [],
                  "dams": [], "crossRefs": []},
        )

    lineage = await _client(handler).resolve_lineage([F1])
    assert lineage.status == NO_PEDIGREE
    assert lineage.individuals == ()


async def test_resolve_rejects_bad_requests_before_network():
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json=_lineage_body())

    client = _client(handler)
    with pytest.raises(RustLineageError):
        await client.resolve_lineage([])
    with pytest.raises(RustLineageError):
        await client.resolve_lineage([F1, F1])
    with pytest.raises(RustLineageError):
        await client.resolve_lineage([F1] * 201)
    assert calls == []


@pytest.mark.parametrize(
    "mutate",
    [
        lambda b: b.update(status="WEIRD"),
        lambda b: b.update(status="NO_PEDIGREE_AVAILABLE",
                           individuals=[F1]),
        lambda b: b.update(sires=[None]),
        lambda b: b.update(individuals=[F1, F1, KID]),
        lambda b: (b.clear(), b.update(status="AVAILABLE")),
        lambda b: b.pop("observed"),
        lambda b: b.update(observed=[True, True]),
    ],
)
async def test_resolve_off_contract_fails_closed(mutate):
    body = _lineage_body()
    mutate(body)

    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json=body)

    with pytest.raises(RustLineageTransportError):
        await _client(handler).resolve_lineage([F1, F2, KID])


async def test_resolve_invalid_and_denied():
    def invalid(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            422, json={"success": False, "error": {"code": "invalid_input", "message": "cycle"}}
        )

    with pytest.raises(RustLineageError):
        await _client(invalid).resolve_lineage([F1, F2])

    def denied(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            401, json={"success": False, "error": {"code": "unauthorized", "message": "no"}}
        )

    with pytest.raises(RustLineageDeniedError):
        await _client(denied).resolve_lineage([F1])


async def test_analysis_pedigree_maps_uuids_to_names():
    accessions = {"G1": F1, "G2": F2, "G3": KID}

    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if "by-number" in url:
            number = url.rsplit("/", 1)[-1]
            if number in accessions:
                return httpx.Response(
                    200, json={"publicId": accessions[number], "accessionNumber": number}
                )
            return httpx.Response(404, json={"success": False})
        return httpx.Response(200, json=_lineage_body())

    pedigree = await _client(handler).resolve_analysis_pedigree(["G1", "G2", "G3", "GHOST"])
    assert pedigree.status == PEDIGREE_AVAILABLE
    # Canonical topo order arrives from Rust verbatim; only the identity
    # space changes (public ids back to names). GHOST has no accession:
    # it leads as an explicit founder so the set stays complete.
    assert pedigree.individuals == ("GHOST", "G1", "G2", "G3")
    assert pedigree.sires == (None, None, None, "G1")
    assert pedigree.dams == (None, None, None, "G2")
    assert pedigree.linked == ("G3",)
    assert pedigree.cross_refs == (None, None, None, CROSS)
    assert pedigree.observed == (True, True, True, True)


async def test_analysis_pedigree_pads_unmapped_founders_first():
    # Mixed population: accession-backed trio plus a genotype with no
    # Rust identity. The unmapped genotype leads as an explicit sorted
    # founder so the triple set covers the full analysis population.
    accessions = {"G1": F1, "G2": F2, "G3": KID}

    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if "by-number" in url:
            number = url.rsplit("/", 1)[-1]
            if number in accessions:
                return httpx.Response(
                    200, json={"publicId": accessions[number], "accessionNumber": number}
                )
            return httpx.Response(404, json={"success": False})
        return httpx.Response(200, json={
            "status": "AVAILABLE",
            "individuals": [F1, F2, KID],
            "sires": [None, None, F1],
            "dams": [None, None, F2],
            "crossRefs": [None, None, CROSS],
            "observed": [True, True, True],
        })

    pedigree = await _client(handler).resolve_analysis_pedigree(["G1", "G2", "G3", "Z9"])
    assert pedigree.status == PEDIGREE_AVAILABLE
    assert pedigree.individuals == ("Z9", "G1", "G2", "G3")
    assert pedigree.sires == (None, None, None, "G1")
    assert pedigree.dams == (None, None, None, "G2")
    assert pedigree.linked == ("G3",)
    assert pedigree.cross_refs == (None, None, None, CROSS)
    assert pedigree.observed == (True, True, True, True)


async def test_analysis_pedigree_no_accessions_is_no_pedigree():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(404, json={"success": False})

    pedigree = await _client(handler).resolve_analysis_pedigree(["G1", "G2"])
    assert pedigree.status == NO_PEDIGREE
    assert pedigree.individuals == ()


async def test_analysis_pedigree_expansion_keeps_ancestors_as_uuids():
    # The cell expands a parent outside the analysis set into the
    # closure: the ancestor keeps its authoritative public-id string
    # (opaque, never invented) and is marked unobserved. No founder
    # narrowing happens anymore — expansion replaced restriction.
    accessions = {"G1": F1, "G3": KID}
    ext = "01999999-0000-7000-8000-000000000099"

    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if "by-number" in url:
            number = url.rsplit("/", 1)[-1]
            if number in accessions:
                return httpx.Response(
                    200, json={"publicId": accessions[number], "accessionNumber": number}
                )
            return httpx.Response(404, json={"success": False})
        return httpx.Response(200, json={
            "status": "AVAILABLE",
            "individuals": [F1, ext, KID],
            "sires": [None, None, F1],
            "dams": [None, None, ext],
            "crossRefs": [None, None, CROSS],
            "observed": [True, False, True],
        })

    pedigree = await _client(handler).resolve_analysis_pedigree(["G1", "G3"])
    assert pedigree.status == PEDIGREE_AVAILABLE
    assert pedigree.individuals == ("G1", ext, "G3")
    assert pedigree.sires == (None, None, "G1")
    assert pedigree.dams == (None, None, ext)
    assert pedigree.linked == ("G3",)
    assert pedigree.cross_refs == (None, None, CROSS)
    assert pedigree.observed == (True, False, True)


async def test_analysis_pedigree_validates_names_before_network():
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(404, json={"success": False})

    client = _client(handler)
    with pytest.raises(RustLineageError):
        await client.resolve_analysis_pedigree([])
    with pytest.raises(RustLineageError):
        await client.resolve_analysis_pedigree(["G1", "G1"])
    with pytest.raises(RustLineageError):
        await client.resolve_analysis_pedigree([""])
    assert calls == []
