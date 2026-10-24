"""Focused tests for the Perplexity-style citation contract.

Covers the three-part seam: the context shown to the model numbered [1..N],
the evidence pack accepting those numbers as valid citations, and the
envelope emitting deterministic numbered_sources in context order.
"""

from types import SimpleNamespace

from app.modules.ai.services.engine import MultiTierLLMService
from app.services.chat.message_service import MessageService


def _doc(doc_id, title):
    return SimpleNamespace(
        doc_id=doc_id,
        doc_type="trial",
        title=title,
        content="content",
        similarity=0.9,
        source_id="trials",
        source_type="database",
    )


def test_system_prompt_defines_citation_format():
    """The model must be told the exact [n] contract — 'cite sources' is not enough."""
    template = MultiTierLLMService.SYSTEM_PROMPT_TEMPLATE
    assert "CITATION CONTRACT" in template
    assert "[n]" in template
    assert "Never invent [n]" in template


def test_evidence_pack_accepts_display_numbers_as_citations():
    """A correct [1]/[2] citation must validate — pack carries display numbers."""
    pack = MessageService.build_evidence_pack([_doc("TRIAL-1", "T1"), _doc("TRIAL-2", "T2")], None, None)
    assert "1" in pack.evidence_refs
    assert "2" in pack.evidence_refs
    assert "TRIAL-1" in pack.evidence_refs


def test_cited_numbers_pass_validation_against_pack():
    """End of the broken middle: model cites [1], validator accepts it."""
    pack = MessageService.build_evidence_pack([_doc("TRIAL-1", "T1")], None, None)
    validation, _ = MessageService.validate_response_content(
        "IR64 yielded 6.2 t/ha in the trial [1].", [ _doc("TRIAL-1", "T1") ], None, None
    )
    assert validation.valid, validation.errors
    assert "1" in pack.evidence_refs


def test_envelope_numbered_sources_follow_context_order():
    """numbered_sources must be deterministic: context order, not set order."""
    pack = MessageService.build_evidence_pack([_doc("TRIAL-9", "Ninth"), _doc("TRIAL-3", "Third")], None, None)
    validation, _ = MessageService.validate_response_content(
        "Nothing cited here.", [_doc("TRIAL-9", "Ninth"), _doc("TRIAL-3", "Third")], None, None
    )
    envelope = MessageService.build_reevu_envelope(
        "Nothing cited here.", pack, validation,
        [_doc("TRIAL-9", "Ninth"), _doc("TRIAL-3", "Third")], None,
    )
    sources = envelope["numbered_sources"]
    assert [(s["number"], s["entity_id"]) for s in sources] == [(1, "TRIAL-9"), (2, "TRIAL-3")]


def test_invented_citation_still_fails_validation():
    """The contract cuts both ways: [9] with 2 records must fail."""
    docs = [_doc("TRIAL-1", "T1"), _doc("TRIAL-2", "T2")]
    pack = MessageService.build_evidence_pack(docs, None, None)
    validation, _ = MessageService.validate_response_content(
        "Secret third trial proves everything [9].", docs, None, None
    )
    assert not validation.valid
    assert any("citation_mismatch" in error for error in validation.errors)
