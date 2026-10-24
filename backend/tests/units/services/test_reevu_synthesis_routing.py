"""Focused tests for REEVU intelligent routing (general synthesis vs evidence).

Covers the OrchestrationService rule: a turn that requested and retrieved no
domain evidence (no function call, no context docs, conclusive detection) is
general-knowledge synthesis — the model's answer is kept and labeled instead
of clobbered. Strict validation is preserved whenever evidence was expected.
"""

from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

import pytest

from app.schemas.chat import ChatRequest
from app.services.chat.orchestration_service import OrchestrationService


def _user():
    return SimpleNamespace(id=1, organization_id=1)


def _reevu_service():
    svc = SimpleNamespace()
    svc.get_or_create_user_context = AsyncMock(return_value={"context": "ok"})
    svc.update_interaction_stats = AsyncMock(return_value=None)
    svc.save_episodic_memory = AsyncMock(return_value=None)
    return svc


def _llm_service(content):
    svc = SimpleNamespace()

    async def mock_chat(*args, **kwargs):
        return SimpleNamespace(
            content=content,
            provider=SimpleNamespace(value="nvidia_nim"),
            model="nvidia/nemotron-3-ultra-550b-a55b",
            model_confirmed=True,
            cached=False,
            latency_ms=10.0,
        )

    svc.chat = mock_chat
    return svc


def _patch_session(svc, llm):
    async def mock_setup():
        from app.modules.ai.services.capability_registry import CapabilityRegistry

        return llm, None, CapabilityRegistry()

    svc._setup_session = mock_setup
    svc._enforce_quota = AsyncMock(return_value=None)
    svc._init_user_context = AsyncMock(return_value=None)


async def _run(svc, message, detect_return, search_return, validation_return, include_context=False):
    from app.services.chat import orchestration_service as orch_module

    with patch.object(
        orch_module.FunctionCallingService, "detect_function_call", return_value=detect_return
    ), patch(
        "app.services.chat.session_service.SessionService.get_breeding_service",
        new=AsyncMock(
            return_value=SimpleNamespace(search_breeding_knowledge=AsyncMock(return_value=search_return))
        ),
    ), patch(
        "app.services.chat.message_service.MessageService.validate_response_content",
        return_value=validation_return,
    ):
        request = ChatRequest(message=message, include_context=include_context)
        return await svc.handle_chat(request)


async def test_general_synthesis_keeps_model_answer_and_labels_it():
    """No function, no docs, conclusive detection + failed validation → synthesis."""
    svc = OrchestrationService(SimpleNamespace(rollback=AsyncMock()), _user(), _reevu_service())
    _patch_session(svc, _llm_service("Photosynthesis uses light, water and CO2 in 3 stages."))
    invalid = SimpleNamespace(valid=False, errors=["claim[0] has no supporting evidence"])
    empty_pack = SimpleNamespace(evidence_refs=set(), calculation_ids=set())

    response = await _run(svc, "What is photosynthesis?", None, [], (invalid, empty_pack))

    assert response.message == "Photosynthesis uses light, water and CO2 in 3 stages."
    assert response.policy_validation["valid"] is False
    assert response.policy_validation.get("synthesis_mode") == "general_knowledge"
    assert "safe_failure" not in response.policy_validation


async def test_function_path_stays_strict_on_invalid_response():
    """A detected function means evidence was expected → clobber preserved."""
    function_call = SimpleNamespace(
        name="search_trials",
        parameters={"crop": "rice"},
        to_dict=lambda: {"name": "search_trials", "parameters": {"crop": "rice"}},
    )
    svc = OrchestrationService(SimpleNamespace(rollback=AsyncMock()), _user(), _reevu_service())
    _patch_session(svc, _llm_service("Rice trials yielded 5 tons in 3 locations."))
    invalid = SimpleNamespace(valid=False, errors=["claim[0] has no supporting evidence"])
    empty_pack = SimpleNamespace(evidence_refs=set(), calculation_ids=set())

    from app.services.chat import orchestration_service as orch_module

    with patch.object(
        orch_module.FunctionCallingService, "detect_function_call", return_value=function_call
    ), patch(
        "app.services.chat.session_service.SessionService.get_breeding_service",
        new=AsyncMock(
            return_value=SimpleNamespace(search_breeding_knowledge=AsyncMock(return_value=[]))
        ),
    ), patch(
        "app.services.chat.message_service.MessageService.validate_response_content",
        return_value=(invalid, empty_pack),
    ), patch.object(
        OrchestrationService,
        "_build_function_executor",
        return_value=SimpleNamespace(
            execute=AsyncMock(
                return_value={
                    "success": True,
                    "function": "search_trials",
                    "result_type": "result",
                    "data": {"total": 0},
                }
            )
        ),
    ), patch(
        "app.services.chat.message_service.MessageService.extract_function_response_message",
        return_value=None,
    ):
        request = ChatRequest(message="Show rice trials", include_context=False)
        response = await svc.handle_chat(request)

    assert "could not fully verify" in response.message
    assert response.policy_validation.get("safe_failure", {}).get("error_category") == "insufficient_evidence"


async def test_retrieved_docs_keep_strict_validation_without_function():
    """Retrieved context means evidence was expected → clobber preserved."""
    svc = OrchestrationService(SimpleNamespace(rollback=AsyncMock()), _user(), _reevu_service())
    _patch_session(svc, _llm_service("Trial TR-1 yielded 5 tons across 3 seasons."))
    invalid = SimpleNamespace(valid=False, errors=["claim[0] has no supporting evidence"])
    empty_pack = SimpleNamespace(evidence_refs=set(), calculation_ids=set())
    doc = SimpleNamespace(
        doc_id="doc-1",
        doc_type="trial",
        title="TR-1",
        content="Trial TR-1 data",
        similarity=0.9,
        source_id="trials",
    )

    response = await _run(svc, "Tell me about TR-1", None, [doc], (invalid, empty_pack), include_context=True)

    assert "cannot verify all claims" in response.message
    assert response.policy_validation.get("safe_failure") is not None


async def test_general_synthesis_with_context_disabled_keeps_answer():
    """include_context=False means no retrieval was even attempted → synthesis."""
    svc = OrchestrationService(SimpleNamespace(rollback=AsyncMock()), _user(), _reevu_service())
    _patch_session(svc, _llm_service("Wheat needs 110 to 130 days to mature."))
    invalid = SimpleNamespace(valid=False, errors=["claim[0] has no supporting evidence"])
    empty_pack = SimpleNamespace(evidence_refs=set(), calculation_ids=set())

    from app.services.chat import orchestration_service as orch_module

    with patch.object(
        orch_module.FunctionCallingService, "detect_function_call", return_value=None
    ), patch(
        "app.services.chat.session_service.SessionService.get_breeding_service",
        new=AsyncMock(
            return_value=SimpleNamespace(search_breeding_knowledge=AsyncMock(return_value=[]))
        ),
    ), patch(
        "app.services.chat.message_service.MessageService.validate_response_content",
        return_value=(invalid, empty_pack),
    ):
        request = ChatRequest(message="How long does wheat take to mature?", include_context=False)
        response = await svc.handle_chat(request)

    assert response.message == "Wheat needs 110 to 130 days to mature."
    assert response.policy_validation.get("synthesis_mode") == "general_knowledge"


async def test_empty_cross_domain_result_falls_back_to_synthesis():
    """Compound retrieval with nothing usable → knowledge answer, not canned dead end."""
    function_call = SimpleNamespace(
        name="cross_domain_query",
        parameters={"query": "BC2 F3 purity"},
        to_dict=lambda: {"name": "cross_domain_query", "parameters": {"query": "BC2 F3 purity"}},
    )
    empty_result = {
        "success": False,
        "function": "cross_domain_query",
        "error": "Cross-domain query could not retrieve requested domains: field",
        "message": "The compound query was recognized, but not enough domain evidence was retrieved.",
        "retrieval_audit": {"services": [], "entities": {}},
    }
    svc = OrchestrationService(SimpleNamespace(rollback=AsyncMock()), _user(), _reevu_service())
    _patch_session(svc, _llm_service("BC2 gives 87.5% recurrent parent genome."))
    invalid = SimpleNamespace(valid=False, errors=["claim[0] has no supporting evidence"])
    empty_pack = SimpleNamespace(evidence_refs=set(), calculation_ids=set())

    from app.services.chat import orchestration_service as orch_module

    with patch.object(
        orch_module.FunctionCallingService, "detect_function_call", return_value=function_call
    ), patch(
        "app.services.chat.session_service.SessionService.get_breeding_service",
        new=AsyncMock(
            return_value=SimpleNamespace(search_breeding_knowledge=AsyncMock(return_value=[]))
        ),
    ), patch.object(
        OrchestrationService,
        "_build_function_executor",
        return_value=SimpleNamespace(execute=AsyncMock(return_value=empty_result)),
    ), patch(
        "app.services.chat.message_service.MessageService.validate_response_content",
        return_value=(invalid, empty_pack),
    ), patch(
        "app.services.chat.message_service.MessageService.extract_function_response_message",
        return_value=empty_result["message"],
    ):
        request = ChatRequest(message="BC2 F3 purity?", include_context=False)
        response = await svc.handle_chat(request)

    assert response.message == "BC2 gives 87.5% recurrent parent genome."
    assert response.policy_validation.get("synthesis_mode") == "general_knowledge"
    assert "safe_failure" not in response.policy_validation
