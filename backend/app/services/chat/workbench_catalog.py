"""Static REEVU workbench catalog definitions.

These definitions are backend authority for the first-wave REEVU workbench
surface. They are deliberately separated from the persistence service so the
service stays focused on case state and transaction orchestration.
"""

from __future__ import annotations

from typing import Any


BUILTIN_CONNECTOR_TOOLS: tuple[dict[str, Any], ...] = (
    {
        "connector_id": "breeding.search",
        "display_name": "breeding.search",
        "category": "internal-db",
        "description": "Search germplasm, varieties, parentage, and breeding records inside tenant scope.",
        "authority_level": "canonical_reevu_trusted_surface",
        "trust_state": "trusted",
        "permissions": ["breeding:read"],
        "audit_event": "reevu.tool.breeding_search",
        "health_status": "available",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "breeding",
        "lifecycle_state": "beta",
    },
    {
        "connector_id": "trial.rank",
        "display_name": "trial.rank",
        "category": "brapi",
        "description": "Rank trial and study performance using scoped phenotyping/trial evidence.",
        "authority_level": "canonical_reevu_trusted_surface",
        "trust_state": "trusted",
        "permissions": ["trials:read", "phenotyping:read"],
        "audit_event": "reevu.tool.trial_rank",
        "health_status": "available",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "phenotyping",
        "lifecycle_state": "beta",
    },
    {
        "connector_id": "phenotype.compare",
        "display_name": "phenotype.compare",
        "category": "internal-db",
        "description": "Compare observation and trait evidence across germplasm and trials.",
        "authority_level": "canonical_reevu_trusted_surface",
        "trust_state": "trusted",
        "permissions": ["phenotyping:read"],
        "audit_event": "reevu.tool.phenotype_compare",
        "health_status": "available",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "phenotyping",
        "lifecycle_state": "beta",
    },
    {
        "connector_id": "weather.enrich",
        "display_name": "weather.enrich",
        "category": "weather",
        "description": "Attach coordinate-grounded weather enrichment when provider authority is available.",
        "authority_level": "partial_dependent_enrichment",
        "trust_state": "partial",
        "permissions": ["environment:read"],
        "audit_event": "reevu.tool.weather_enrich",
        "health_status": "partial_authority",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "field_operations",
        "lifecycle_state": "partial",
    },
    {
        "connector_id": "protocol.enrich",
        "display_name": "protocol.enrich",
        "category": "document",
        "description": "Enrich protocol drafts as reviewable context without promoting generated text to authority.",
        "authority_level": "partial_dependent_enrichment",
        "trust_state": "partial",
        "permissions": ["knowledge:read", "documents:write_draft"],
        "audit_event": "reevu.tool.protocol_enrich",
        "health_status": "partial_authority",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "knowledge",
        "lifecycle_state": "partial",
    },
    {
        "connector_id": "gblup.compute",
        "display_name": "gblup.compute",
        "category": "rust-compute",
        "description": "Run deterministic breeding-value compute over scoped evidence.",
        "authority_level": "canonical_reevu_trusted_surface",
        "trust_state": "trusted",
        "permissions": ["breeding:compute"],
        "audit_event": "reevu.tool.gblup_compute",
        "health_status": "available",
        "capability_id": "reevu.agricultural_intelligence",
        "owner_domain": "breeding",
        "lifecycle_state": "beta",
    },
    {
        "connector_id": "artifact.export",
        "display_name": "artifact.export",
        "category": "document",
        "description": "Export generated or retrieved artifacts after review.",
        "authority_level": "human_reviewed_export_surface",
        "trust_state": "requires_review",
        "permissions": ["artifacts:export"],
        "audit_event": "reevu.tool.artifact_export",
        "health_status": "approval_required",
        "capability_id": "reevu.case_files",
        "owner_domain": "intelligence",
        "lifecycle_state": "beta",
    },
    {
        "connector_id": "workspace.navigate",
        "display_name": "workspace.navigate",
        "category": "workspace",
        "description": "Navigate the BijMantra shell without changing tenant data.",
        "authority_level": "workspace_utility_surface",
        "trust_state": "model_synthesis",
        "permissions": ["workspace:navigate"],
        "audit_event": "reevu.tool.workspace_navigate",
        "health_status": "available",
        "capability_id": "bijmantra.shell",
        "owner_domain": "intelligence",
        "lifecycle_state": "beta",
    },
)


PLAYBOOK_DEFINITIONS: tuple[dict[str, Any], ...] = (
    {
        "id": "compare-varieties",
        "title": "Compare Varieties",
        "description": "Compare variety performance with trait, trial, evidence, and release-readiness lanes.",
        "lanes": ["breeding", "phenotyping", "seed_operations"],
        "trigger_hint": "Compare two or more varieties for yield, disease, quality, or release readiness.",
        "trust_state": "trusted",
        "steps": [
            {"id": "scope", "title": "Define comparison scope", "status": "queued", "lane": "breeding"},
            {
                "id": "retrieve",
                "title": "Retrieve trial and phenotype evidence",
                "status": "queued",
                "lane": "phenotyping",
            },
            {
                "id": "synthesize",
                "title": "Synthesize performance, gaps, and tradeoffs",
                "status": "queued",
                "lane": "breeding",
            },
            {
                "id": "review",
                "title": "Prepare recommendation for human review",
                "status": "queued",
                "lane": "seed_operations",
            },
        ],
    },
    {
        "id": "diagnose-trial-failure",
        "title": "Diagnose Trial Failure",
        "description": "Inspect trial design, phenotype signals, agronomy, weather, and pathology risks.",
        "lanes": ["phenotyping", "agronomy", "climate", "pathology"],
        "trigger_hint": "Why did this trial underperform, and what evidence is missing?",
        "trust_state": "requires_review",
        "steps": [
            {
                "id": "trial-health",
                "title": "Review trial design and observation completeness",
                "status": "queued",
                "lane": "phenotyping",
            },
            {
                "id": "field-context",
                "title": "Check agronomy and field-operation context",
                "status": "queued",
                "lane": "agronomy",
            },
            {
                "id": "partial-weather",
                "title": "Attach weather as partial enrichment only",
                "status": "queued",
                "lane": "climate",
            },
            {
                "id": "failure-hypotheses",
                "title": "Rank evidence-backed failure hypotheses",
                "status": "queued",
                "lane": "pathology",
            },
        ],
    },
    {
        "id": "plan-cross",
        "title": "Plan Cross",
        "description": "Evaluate parents, traits, genetic gain, nursery constraints, and risk.",
        "lanes": ["breeding", "phenotyping", "economics"],
        "trigger_hint": "Plan a cross for disease resistance, quality, yield, or market fit.",
        "trust_state": "requires_review",
        "steps": [
            {"id": "parent-scope", "title": "Resolve candidate parents", "status": "queued", "lane": "breeding"},
            {"id": "trait-stack", "title": "Compare target trait evidence", "status": "queued", "lane": "phenotyping"},
            {"id": "gain-risk", "title": "Estimate genetic-gain and downstream risk", "status": "queued", "lane": "breeding"},
            {"id": "economics", "title": "Surface cost and release tradeoffs", "status": "queued", "lane": "economics"},
        ],
    },
    {
        "id": "validate-recommendation",
        "title": "Validate Recommendation",
        "description": "Pressure-test assumptions, evidence, uncertainty, and authority gaps.",
        "lanes": ["breeding", "agronomy", "climate", "economics"],
        "trigger_hint": "Validate this recommendation before I act.",
        "trust_state": "requires_review",
        "steps": [
            {"id": "claim-map", "title": "Map every claim to evidence", "status": "queued", "lane": "breeding"},
            {
                "id": "gap-check",
                "title": "Identify missing authority and partial enrichments",
                "status": "queued",
                "lane": "climate",
            },
            {"id": "counterfactuals", "title": "Generate risk counterfactuals", "status": "queued", "lane": "agronomy"},
            {
                "id": "approval",
                "title": "Route high-impact outcome to approval gate",
                "status": "queued",
                "lane": "economics",
            },
        ],
    },
    {
        "id": "prepare-release-dossier",
        "title": "Prepare Release Dossier",
        "description": "Assemble trial, quality, provenance, and decision evidence for review.",
        "lanes": ["breeding", "phenotyping", "seed_operations", "economics"],
        "trigger_hint": "Prepare a release dossier for this candidate.",
        "trust_state": "requires_review",
        "steps": [
            {"id": "candidate", "title": "Resolve candidate and lineage", "status": "queued", "lane": "breeding"},
            {
                "id": "trial-evidence",
                "title": "Assemble trial and quality evidence",
                "status": "queued",
                "lane": "phenotyping",
            },
            {
                "id": "seed-readiness",
                "title": "Check seed operations readiness",
                "status": "queued",
                "lane": "seed_operations",
            },
            {"id": "dossier", "title": "Draft review dossier artifact", "status": "queued", "lane": "economics"},
        ],
    },
    {
        "id": "seed-inventory-risk",
        "title": "Seed Inventory Risk",
        "description": "Assess inventory availability, viability, dispatch risk, and replenishment needs.",
        "lanes": ["seed_operations", "economics"],
        "trigger_hint": "Assess seed inventory risk for the next dispatch window.",
        "trust_state": "requires_review",
        "steps": [
            {
                "id": "inventory",
                "title": "Retrieve seedlot inventory and viability context",
                "status": "queued",
                "lane": "seed_operations",
            },
            {
                "id": "risk",
                "title": "Score shortage, aging, and dispatch risks",
                "status": "queued",
                "lane": "seed_operations",
            },
            {
                "id": "mitigation",
                "title": "Prepare mitigation options and approval needs",
                "status": "queued",
                "lane": "economics",
            },
        ],
    },
)


LANE_DESCRIPTIONS: dict[str, str] = {
    "breeding": "Genetics, parentage, germplasm, selection, and crossing logic.",
    "phenotyping": "Trait observations, trial measurements, and comparison evidence.",
    "agronomy": "Crop management, field operations, and seasonal context.",
    "pathology": "Disease pressure, resistance claims, and crop-protection signals.",
    "climate": "Weather and climate enrichment; partial unless live authority is formally promoted.",
    "economics": "Cost, market, supply-chain, and release tradeoffs.",
    "seed_operations": "Seed inventory, viability, processing, dispatch, and operational risk.",
}


TRUST_PROMOTION_REQUIREMENTS: tuple[dict[str, str], ...] = (
    {
        "gate": "repo_grounded_audit",
        "description": "A fresh audit must identify current trusted, partial, and out-of-scope surfaces.",
    },
    {
        "gate": "tests",
        "description": "Automated tests must prove tenant scope, source authority, safe-failure, and no silent promotion.",
    },
    {
        "gate": "runtime_evidence",
        "description": "Runtime receipts must show stable provider/tool health and evidence provenance.",
    },
    {
        "gate": "accepted_ownership_decision",
        "description": "A new accepted decision must name the owning cell, data authority, trust boundary, and falsifiable promotion tests.",
    },
)


TRUST_PROMOTION_DOCS = [
    "requires decision: REEVU cell ownership and trust-boundary promotion",
]
