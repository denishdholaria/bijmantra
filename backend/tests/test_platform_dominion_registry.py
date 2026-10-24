from pathlib import Path

import yaml

from app.domains.registry import (
    DOMAIN_BOUNDARIES,
    DOMAIN_CAPABILITY_CODE_ROOTS,
    DOMAIN_GROWTH_POLICY,
)
from app.domains.knowledge.capabilities.research_asset_core.domain import (
    FEDERATED_AUDIT_ACTIONS,
)
from app.platform.dominions import (
    CAPABILITY_MANIFESTS,
    DOMINION_REGISTRY,
    PLATFORM_STANDARDS_SPINE,
    backend_route_matches,
    capabilities_for_backend_route,
    capabilities_for_dominion,
    dominions_for_domain,
    resolve_capability_manifest,
    resolve_dominion,
)


REPO_ROOT = Path(__file__).resolve().parents[2]


def test_domain_registry_is_open_not_a_fixed_taxonomy() -> None:
    assert DOMAIN_GROWTH_POLICY == "open_registry_not_fixed_taxonomy"
    assert set(DOMAIN_BOUNDARIES) >= {
        "breeding",
        "germplasm",
        "phenotyping",
        "field_operations",
        "intelligence",
        "commercial",
        "knowledge",
    }
    assert "knowledge.research_asset_core" in DOMAIN_CAPABILITY_CODE_ROOTS
    assert "germplasm.accession_passport" in DOMAIN_CAPABILITY_CODE_ROOTS
    assert "field_operations.trial_analysis" in DOMAIN_CAPABILITY_CODE_ROOTS


def test_dominions_are_product_suites_not_backend_domains() -> None:
    assert len(DOMINION_REGISTRY) >= 10
    assert "intelligence_fabric" in DOMINION_REGISTRY
    assert "plant_science_rnd" in DOMINION_REGISTRY
    assert "scientific_publishing_fair_exchange" in DOMINION_REGISTRY
    assert "intelligence_fabric" not in DOMAIN_BOUNDARIES
    assert resolve_dominion("intelligence_fabric").primary_domains == ("intelligence",)
    assert dominions_for_domain("intelligence")


def test_platform_standards_spine_keeps_brapi_and_fair_visible() -> None:
    assert "BrAPI v2.1" in PLATFORM_STANDARDS_SPINE
    assert "FAIR" in PLATFORM_STANDARDS_SPINE
    assert "MCPD" in PLATFORM_STANDARDS_SPINE
    assert "MIAPPE" in PLATFORM_STANDARDS_SPINE
    assert "Crop Ontology" in PLATFORM_STANDARDS_SPINE
    assert "DataCite DOI" in PLATFORM_STANDARDS_SPINE


def test_capability_manifests_reference_valid_dominions_and_domains() -> None:
    assert CAPABILITY_MANIFESTS

    for manifest in CAPABILITY_MANIFESTS.values():
        assert manifest.dominion in DOMINION_REGISTRY
        assert manifest.owner_domain in DOMAIN_BOUNDARIES
        assert set(manifest.supporting_domains).issubset(DOMAIN_BOUNDARIES)
        assert manifest.required_permissions
        assert manifest.suggested_roles
        assert manifest.semantic_spine_adrs == ()
        assert manifest.implementation_status == "legacy_python_prototype_evidence"
        assert manifest.destination_authority is False
        assert manifest.install_behavior
        assert manifest.uninstall_behavior
        assert manifest.data_scopes
        assert manifest.audit_events
        assert manifest.backend_routes
        assert manifest.frontend_routes
        assert manifest.tests


def test_active_capability_manifests_have_legacy_prototype_backend_packs() -> None:
    for manifest in CAPABILITY_MANIFESTS.values():
        if manifest.lifecycle != "active":
            continue

        assert manifest.backend_code_root is not None
        capability_root = REPO_ROOT / manifest.backend_code_root
        capability_key = f"{manifest.owner_domain}.{capability_root.name}"
        capability_pack = yaml.safe_load((capability_root / "capability.yaml").read_text())

        assert capability_root.is_dir()
        assert capability_key in DOMAIN_CAPABILITY_CODE_ROOTS
        assert DOMAIN_CAPABILITY_CODE_ROOTS[capability_key].backend_root == manifest.backend_code_root
        assert capability_pack["id"] == manifest.id


def test_brapi_remains_primary_standard_for_breeding_community_paths() -> None:
    trial_analysis = resolve_capability_manifest("plant_science_rnd.trial_analysis")
    accession_passport = resolve_capability_manifest("germplasm_global_seed_registry.accession_passport")

    assert trial_analysis is not None
    assert accession_passport is not None
    assert "BrAPI v2.1" in trial_analysis.standards
    assert "BrAPI v2.1" in accession_passport.standards
    assert any(route.startswith("/brapi/v2") for route in trial_analysis.backend_routes)
    assert any(route.startswith("/brapi/v2") for route in accession_passport.backend_routes)


def test_publishers_is_a_first_class_fair_exchange_capability() -> None:
    publishers = resolve_capability_manifest("scientific_publishing_fair_exchange.ai_native_publications")

    assert publishers is not None
    assert publishers.owner_domain == "knowledge"
    assert "intelligence" in publishers.supporting_domains
    assert "FAIR" in publishers.standards
    assert "JSON-LD" in publishers.standards
    assert "DataCite DOI" in publishers.standards
    assert publishers.semantic_spine_adrs == ()
    assert publishers.implementation_status == "legacy_python_prototype_evidence"
    assert publishers.destination_authority is False
    assert "publisher_editor" in publishers.suggested_roles
    assert "DOI" in publishers.install_behavior
    assert "publication.hil_signed_off" in publishers.audit_events
    assert ".github/docs/denish-ideas/2026-05-21-bijmantra-publishers.md" in publishers.source_context


def test_research_asset_core_is_legacy_python_prototype_evidence() -> None:
    research_assets = resolve_capability_manifest(
        "scientific_publishing_fair_exchange.research_asset_core"
    )

    assert research_assets is not None
    assert research_assets.owner_domain == "knowledge"
    assert research_assets.lifecycle == "active"
    assert "intelligence" in research_assets.supporting_domains
    assert "FAIR" in research_assets.standards
    assert "BrAPI v2.1" in research_assets.standards
    assert research_assets.semantic_spine_adrs == ()
    assert research_assets.implementation_status == "legacy_python_prototype_evidence"
    assert research_assets.destination_authority is False
    assert "/api/v2/fair-metadata/*" in research_assets.backend_routes
    assert "/api/v2/federated-assets/*" in research_assets.backend_routes
    assert "research_assets.promote_fair" in research_assets.required_permissions
    assert research_assets.audit_events == FEDERATED_AUDIT_ACTIONS
    assert ".github/docs/denish-ideas/2026-05-19-future-direction.md" in (
        research_assets.source_context
    )


def test_capabilities_are_grouped_by_dominion_without_becoming_domain_folders() -> None:
    intelligence_capabilities = capabilities_for_dominion("intelligence_fabric")

    assert intelligence_capabilities
    assert all(capability.dominion == "intelligence_fabric" for capability in intelligence_capabilities)
    assert all(capability.owner_domain in DOMAIN_BOUNDARIES for capability in intelligence_capabilities)


def test_backend_route_patterns_match_concrete_capability_paths() -> None:
    assert backend_route_matches("/api/v2/knowledge-graph/*", "/api/v2/knowledge-graph")
    assert backend_route_matches("/api/v2/knowledge-graph/*", "/api/v2/knowledge-graph/edges")
    assert backend_route_matches(
        "/api/v2/knowledge-graph/*",
        "/api/v2/knowledge-graph/evidence-pack?asset_id=IR64",
    )
    assert not backend_route_matches("/api/v2/knowledge-graph/*", "/api/v2/knowledge")


def test_capabilities_can_be_resolved_from_backend_routes() -> None:
    knowledge_graph_capabilities = capabilities_for_backend_route("/api/v2/knowledge-graph/edges")
    inventory_capabilities = capabilities_for_backend_route("/api/v2/inventory/seed-lots")

    assert [capability.id for capability in knowledge_graph_capabilities] == [
        "intelligence_fabric.knowledge_graph"
    ]
    assert "seedops_commercialization.seed_lot_traceability" in {
        capability.id for capability in inventory_capabilities
    }


def test_seed_lot_traceability_manifest_owns_adjustment_write_candidate() -> None:
    manifest = resolve_capability_manifest("seedops_commercialization.seed_lot_traceability")
    assert manifest is not None

    assert manifest.dominion == "seedops_commercialization"
    assert manifest.owner_domain == "germplasm"
    assert manifest.lifecycle == "planned"
    assert "seedops.seed_lots.adjust" in manifest.required_permissions
    assert "organization" in manifest.data_scopes
    assert "lot" in manifest.data_scopes
    assert "seed_lot.adjusted" in manifest.audit_events
    assert "/api/v2/seed-inventory/*" in manifest.backend_routes
    assert "contracts/prototype-evidence/seedlot-inventory-adjustment.json" in (
        manifest.source_context
    )
    assert "backend/tests/test_seedlot_inventory_adjustment_migration.py" in manifest.tests
    assert "crates/bijmantra-server/src/lib.rs" in manifest.tests

    candidate_capabilities = capabilities_for_backend_route("/api/v2/seed-inventory/adjustments")
    assert "seedops_commercialization.seed_lot_traceability" in {
        capability.id for capability in candidate_capabilities
    }


def test_knowledge_graph_manifest_points_to_legacy_prototype_capability_pack() -> None:
    manifest = resolve_capability_manifest("intelligence_fabric.knowledge_graph")

    assert manifest is not None
    assert manifest.backend_code_root == "backend/app/domains/intelligence/capabilities/knowledge_graph"
    assert (REPO_ROOT / manifest.backend_code_root).is_dir()
    assert "tests/domains/intelligence" in manifest.tests
    assert manifest.destination_authority is False


def test_research_asset_manifest_points_to_legacy_prototype_capability_pack() -> None:
    manifest = resolve_capability_manifest(
        "scientific_publishing_fair_exchange.research_asset_core"
    )

    assert manifest is not None
    assert manifest.backend_code_root == "backend/app/domains/knowledge/capabilities/research_asset_core"
    assert (REPO_ROOT / manifest.backend_code_root).is_dir()
    assert "tests/domains/knowledge/capabilities/research_asset_core" in manifest.tests
    assert manifest.destination_authority is False


def test_germplasm_accession_passport_manifest_points_to_legacy_prototype_capability_pack() -> None:
    manifest = resolve_capability_manifest("germplasm_global_seed_registry.accession_passport")

    assert manifest is not None
    assert manifest.backend_code_root == "backend/app/domains/germplasm/capabilities/accession_passport"
    assert (REPO_ROOT / manifest.backend_code_root).is_dir()
    assert "BrAPI v2.1" in manifest.standards
    assert "MCPD" in manifest.standards
    assert manifest.destination_authority is False


def test_trial_analysis_manifest_points_to_legacy_prototype_capability_pack() -> None:
    manifest = resolve_capability_manifest("plant_science_rnd.trial_analysis")

    assert manifest is not None
    assert manifest.backend_code_root == "backend/app/domains/field_operations/capabilities/trial_analysis"
    assert (REPO_ROOT / manifest.backend_code_root).is_dir()
    assert "BrAPI v2.1" in manifest.standards
    assert "MIAPPE" in manifest.standards
    assert manifest.destination_authority is False


def test_knowledge_graph_capability_pack_manifest_matches_registry() -> None:
    manifest = resolve_capability_manifest("intelligence_fabric.knowledge_graph")
    assert manifest is not None

    capability_manifest = yaml.safe_load(
        (REPO_ROOT / manifest.backend_code_root / "capability.yaml").read_text()
    )

    assert capability_manifest["id"] == manifest.id
    assert capability_manifest["title"] == manifest.title
    assert capability_manifest["dominion"] == manifest.dominion
    assert capability_manifest["owner_domain"] == manifest.owner_domain
    assert tuple(capability_manifest["supporting_domains"]) == manifest.supporting_domains
    assert tuple(capability_manifest["standards"]) == manifest.standards
    assert tuple(capability_manifest["semantic_spine_adrs"]) == manifest.semantic_spine_adrs
    assert capability_manifest["implementation_status"] == manifest.implementation_status
    assert capability_manifest["destination_authority"] is manifest.destination_authority
    assert tuple(capability_manifest["frontend_routes"]) == manifest.frontend_routes
    assert tuple(capability_manifest["backend_routes"]) == manifest.backend_routes
    assert tuple(capability_manifest["data_scopes"]) == manifest.data_scopes
    assert tuple(capability_manifest["required_permissions"]) == manifest.required_permissions
    assert tuple(capability_manifest["suggested_roles"]) == manifest.suggested_roles
    assert tuple(capability_manifest["audit_events"]) == manifest.audit_events
    assert tuple(capability_manifest["source_context"]) == manifest.source_context


def test_backend_capability_pack_manifests_match_registered_capabilities() -> None:
    manifest_paths = sorted((REPO_ROOT / "backend/app/domains").glob("*/capabilities/*/capability.yaml"))

    assert manifest_paths
    for manifest_path in manifest_paths:
        capability_manifest = yaml.safe_load(manifest_path.read_text())
        registered = resolve_capability_manifest(capability_manifest["id"])

        assert registered is not None
        assert capability_manifest["title"] == registered.title
        assert capability_manifest["dominion"] == registered.dominion
        assert capability_manifest["owner_domain"] == registered.owner_domain
        assert capability_manifest["lifecycle"] == registered.lifecycle
        assert capability_manifest["implementation_status"] == registered.implementation_status
        assert capability_manifest["destination_authority"] is registered.destination_authority
        assert tuple(capability_manifest["semantic_spine_adrs"]) == registered.semantic_spine_adrs
        assert tuple(capability_manifest["backend_routes"]) == registered.backend_routes
        assert tuple(capability_manifest["required_permissions"]) == registered.required_permissions
        assert tuple(capability_manifest["data_scopes"]) == registered.data_scopes
        assert tuple(capability_manifest["audit_events"]) == registered.audit_events


def test_research_asset_capability_manifest_matches_domain_audit_contract() -> None:
    manifest = resolve_capability_manifest(
        "scientific_publishing_fair_exchange.research_asset_core"
    )
    assert manifest is not None

    capability_manifest = yaml.safe_load(
        (REPO_ROOT / manifest.backend_code_root / "capability.yaml").read_text()
    )

    assert manifest.audit_events == FEDERATED_AUDIT_ACTIONS
    assert tuple(capability_manifest["audit_events"]) == FEDERATED_AUDIT_ACTIONS


def test_frontend_capability_seed_matches_knowledge_graph_manifest() -> None:
    manifest = resolve_capability_manifest("intelligence_fabric.knowledge_graph")
    assert manifest is not None
    frontend_source = (
        REPO_ROOT / "frontend/src/framework/registry/capabilities.ts"
    ).read_text()

    assert f"id: '{manifest.id}'" in frontend_source
    assert f"ownerDomain: '{manifest.owner_domain}'" in frontend_source
    for route in manifest.frontend_routes:
        assert f"'{route}'" in frontend_source
    for route in manifest.backend_routes:
        assert f"'{route}'" in frontend_source
    for permission in manifest.required_permissions:
        assert f"'{permission}'" in frontend_source
    for audit_event in manifest.audit_events:
        assert f"'{audit_event}'" in frontend_source


def test_frontend_capability_seed_matches_research_asset_manifest() -> None:
    manifest = resolve_capability_manifest(
        "scientific_publishing_fair_exchange.research_asset_core"
    )
    assert manifest is not None
    frontend_source = (
        REPO_ROOT / "frontend/src/framework/registry/capabilities.ts"
    ).read_text()

    assert f"id: '{manifest.id}'" in frontend_source
    assert f"ownerDomain: '{manifest.owner_domain}'" in frontend_source
    assert f"lifecycle: '{manifest.lifecycle}'" in frontend_source
    for route in manifest.frontend_routes:
        assert f"'{route}'" in frontend_source
    for route in manifest.backend_routes:
        assert f"'{route}'" in frontend_source
    for permission in manifest.required_permissions:
        assert f"'{permission}'" in frontend_source
    for audit_event in manifest.audit_events:
        assert f"'{audit_event}'" in frontend_source


def test_frontend_capability_seed_matches_accession_passport_manifest() -> None:
    manifest = resolve_capability_manifest("germplasm_global_seed_registry.accession_passport")
    assert manifest is not None
    frontend_source = (
        REPO_ROOT / "frontend/src/framework/registry/capabilities.ts"
    ).read_text()

    assert f"id: '{manifest.id}'" in frontend_source
    assert f"ownerDomain: '{manifest.owner_domain}'" in frontend_source
    assert f"lifecycle: '{manifest.lifecycle}'" in frontend_source
    for route in manifest.frontend_routes:
        assert f"'{route}'" in frontend_source
    for route in manifest.backend_routes:
        assert f"'{route}'" in frontend_source
    for permission in manifest.required_permissions:
        assert f"'{permission}'" in frontend_source
    for data_scope in manifest.data_scopes:
        assert f"'{data_scope}'" in frontend_source
    for audit_event in manifest.audit_events:
        assert f"'{audit_event}'" in frontend_source
