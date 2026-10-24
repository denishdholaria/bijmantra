"""Evaluation Framework (LLM-as-Judge).

Ported from OpenCode's experimental/evaluation.ts.
Provides structured evaluation with typed questions:
- Choice: pick from criteria with probabilities
- Score: numeric with confidence
- Boolean: yes/no with probability

Used for:
- Automated validation of scientific outputs
- Regression testing for model behavior
- Quality gates for generated content
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Generic, Literal, TypeVar, Union

from app.modules.ai.adapters.events import Usage
from app.modules.ai.services.provider_types import LLMProvider

logger = logging.getLogger(__name__)

ModelID = str  # Type alias for model identifier


# ---------------------------------------------------------------------------
# Question Types
# ---------------------------------------------------------------------------

EvaluationInput = Union[str, dict[str, Any], list[Any]]


class QuestionType(str, Enum):
    CHOICE = "choice"
    SCORE = "score"
    BOOLEAN = "boolean"


@dataclass
class ChoiceCriteria:
    """Criteria for choice questions: map option -> description."""

    criteria: dict[str, str]  # option -> description

    def __post_init__(self):
        if not self.criteria:
            raise ValueError("Choice criteria must be non-empty")


@dataclass
class ScoreCriteria:
    """Criteria for score questions: list of descriptions for score levels."""

    levels: list[str]  # e.g., ["poor", "fair", "good", "excellent"]

    def __post_init__(self):
        if len(self.levels) < 2:
            raise ValueError("Score criteria must have at least 2 levels")


@dataclass
class BooleanCriteria:
    """Optional criteria for boolean questions."""

    true_description: Optional[str] = None
    false_description: Optional[str] = None


@dataclass
class ChoiceQuestion:
    type: Literal["choice"] = "choice"
    instructions: EvaluationInput = ""
    criteria: ChoiceCriteria = field(default_factory=lambda: ChoiceCriteria(criteria={}))


@dataclass
class ScoreQuestion:
    type: Literal["score"] = "score"
    instructions: EvaluationInput = ""
    criteria: ScoreCriteria = field(default_factory=lambda: ScoreCriteria(levels=[]))


@dataclass
class BooleanQuestion:
    type: Literal["boolean"] = "boolean"
    instructions: EvaluationInput = ""
    criteria: Optional[BooleanCriteria] = None


EvaluationQuestion = Union[ChoiceQuestion, ScoreQuestion, BooleanQuestion]
EvaluationQuestions = dict[str, EvaluationQuestion]


# ---------------------------------------------------------------------------
# Answer Types
# ---------------------------------------------------------------------------

@dataclass
class ChoiceAnswer:
    type: Literal["choice"] = "choice"
    choice: str = ""
    probabilities: dict[str, float] = field(default_factory=dict)
    confidence: Optional[float] = None

    def __post_init__(self):
        if self.confidence is not None and not (0 <= self.confidence <= 1):
            raise ValueError("Confidence must be between 0 and 1")
        for p in self.probabilities.values():
            if not (0 <= p <= 1):
                raise ValueError("Probabilities must be between 0 and 1")


@dataclass
class ScoreAnswer:
    type: Literal["score"] = "score"
    score: float = 0.0
    probabilities: dict[str, float] = field(default_factory=dict)
    confidence: Optional[float] = None

    def __post_init__(self):
        if self.confidence is not None and not (0 <= self.confidence <= 1):
            raise ValueError("Confidence must be between 0 and 1")


@dataclass
class BooleanAnswer:
    type: Literal["boolean"] = "boolean"
    probability: float = 0.5  # P(true)

    def __post_init__(self):
        if not (0 <= self.probability <= 1):
            raise ValueError("Probability must be between 0 and 1")


EvaluationAnswer = Union[ChoiceAnswer, ScoreAnswer, BooleanAnswer]
AnswersFor = dict[str, EvaluationAnswer]


# Type helpers for answer mapping
Q = TypeVar("Q", bound=EvaluationQuestion)


def answer_for(question: Q) -> EvaluationAnswer:
    """Get the answer type for a question."""
    if isinstance(question, ChoiceQuestion):
        return ChoiceAnswer()
    if isinstance(question, ScoreQuestion):
        return ScoreAnswer()
    return BooleanAnswer()


# ---------------------------------------------------------------------------
# Evaluation Request/Response
# ---------------------------------------------------------------------------

@dataclass
class EvaluationRequest:
    """Request to evaluate a model output."""

    # The output to evaluate (model response, tool result, etc.)
    output: EvaluationInput

    # Context (prompt, system message, etc.)
    context: Optional[EvaluationInput] = None

    # Questions to answer
    questions: EvaluationQuestions = field(default_factory=dict)

    # Optional model to use for evaluation (defaults to evaluator model)
    model: Optional[ModelID] = None
    provider: Optional[LLMProvider] = None

    # Additional options
    options: dict[str, Any] = field(default_factory=dict)


@dataclass
class EvaluationResponse:
    """Response from evaluation."""

    answers: AnswersFor
    usage: Optional[Usage] = None
    provider_metadata: Optional[dict[str, Any]] = None


# ---------------------------------------------------------------------------
# Evaluation Route (protocol)
# ---------------------------------------------------------------------------

class EvaluationRoute:
    """Route for evaluation requests."""

    def __init__(
        self,
        id: str,
        provider: LLMProvider,
        model: ModelID,
        base_url: str,
        api_key: Optional[str] = None,
    ) -> None:
        self.id = id
        self.provider = provider
        self.model = model
        self.base_url = base_url
        self.api_key = api_key

    async def evaluate(self, request: EvaluationRequest) -> EvaluationResponse:
        """Run evaluation."""
        raise NotImplementedError


# ---------------------------------------------------------------------------
# Evaluation Model (configured evaluator)
# ---------------------------------------------------------------------------

@dataclass
class EvaluationModel:
    """Configured evaluation model."""

    id: ModelID
    provider: LLMProvider
    route: EvaluationRoute

    @classmethod
    def make(cls, id: str, provider: str, route: EvaluationRoute) -> "EvaluationModel":
        return cls(id=ModelID(id), provider=LLMProvider(provider), route=route)


# ---------------------------------------------------------------------------
# Built-in Evaluation Templates
# ---------------------------------------------------------------------------

class EvaluationTemplates:
    """Common evaluation templates for scientific use cases."""

    @staticmethod
    def factual_accuracy() -> EvaluationQuestions:
        """Evaluate factual correctness."""
        return {
            "accuracy": ChoiceQuestion(
                instructions="Is the output factually accurate?",
                criteria=ChoiceCriteria(criteria={
                    "accurate": "All claims are correct and well-supported",
                    "mostly_accurate": "Minor inaccuracies but overall correct",
                    "partially_accurate": "Some correct claims but significant errors",
                    "inaccurate": "Major factual errors",
                }),
            ),
            "hallucination": BooleanQuestion(
                instructions="Does the output contain fabricated information?",
                criteria=BooleanCriteria(
                    true_description="Contains made-up facts, citations, or data",
                    false_description="All information is verifiable or acknowledged as uncertain",
                ),
            ),
        }

    @staticmethod
    def scientific_rigor() -> EvaluationQuestions:
        """Evaluate scientific rigor."""
        return {
            "methodology": ChoiceQuestion(
                instructions="Does the output describe a sound methodology?",
                criteria=ChoiceCriteria(criteria={
                    "rigorous": "Clear, reproducible methodology with appropriate controls",
                    "adequate": "Reasonable approach but missing some details",
                    "weak": "Methodology has significant flaws or gaps",
                    "unsound": "Methodology is fundamentally flawed",
                }),
            ),
            "uncertainty": BooleanQuestion(
                instructions="Does the output acknowledge uncertainty and limitations?",
                criteria=BooleanCriteria(
                    true_description="Explicitly discusses uncertainty, confidence intervals, or limitations",
                    false_description="Presents results as definitive without caveats",
                ),
            ),
            "reproducibility": ScoreQuestion(
                instructions="How reproducible is the described approach?",
                criteria=ScoreCriteria(levels=[
                    "not_reproducible", "barely_reproducible", "reproducible_with_effort", "highly_reproducible"
                ]),
            ),
        }

    @staticmethod
    def code_correctness() -> EvaluationQuestions:
        """Evaluate code correctness."""
        return {
            "syntax": BooleanQuestion(
                instructions="Is the code syntactically valid?",
            ),
            "logic": ChoiceQuestion(
                instructions="Does the code implement the intended logic correctly?",
                criteria=ChoiceCriteria(criteria={
                    "correct": "Implements requirements correctly",
                    "minor_issues": "Minor bugs or edge cases missed",
                    "major_issues": "Significant logical errors",
                    "incorrect": "Fundamentally wrong approach",
                }),
            ),
            "style": ScoreQuestion(
                instructions="Code style and best practices",
                criteria=ScoreCriteria(levels=["poor", "acceptable", "good", "excellent"]),
            ),
        }

    @staticmethod
    def data_quality() -> EvaluationQuestions:
        """Evaluate data analysis output."""
        return {
            "completeness": BooleanQuestion(
                instructions="Does the analysis address all required aspects?",
            ),
            "statistical_soundness": ChoiceQuestion(
                instructions="Are statistical methods appropriate and correctly applied?",
                criteria=ChoiceCriteria(criteria={
                    "sound": "Appropriate tests, correct assumptions, proper interpretation",
                    "mostly_sound": "Minor issues with assumptions or interpretation",
                    "flawed": "Inappropriate tests or major assumption violations",
                    "unsound": "Fundamentally incorrect statistical approach",
                }),
            ),
            "visualization": ScoreQuestion(
                instructions="Quality of data visualizations",
                criteria=ScoreCriteria(levels=["misleading", "basic", "clear", "publication_ready"]),
            ),
        }

    @staticmethod
    def summary_quality() -> EvaluationQuestions:
        """Evaluate summary quality."""
        return {
            "coverage": ChoiceQuestion(
                instructions="Does the summary cover key points?",
                criteria=ChoiceCriteria(criteria={
                    "comprehensive": "All key points covered",
                    "good": "Most key points covered",
                    "partial": "Some key points missing",
                    "poor": "Major omissions",
                }),
            ),
            "conciseness": ScoreQuestion(
                instructions="Is the summary concise without losing important detail?",
                criteria=ScoreCriteria(levels=["verbose", "adequate", "concise", "very_concise"]),
            ),
            "faithfulness": BooleanQuestion(
                instructions="Is the summary faithful to the source (no added info)?",
            ),
        }


# ---------------------------------------------------------------------------
# Evaluation Runner
# ---------------------------------------------------------------------------

class EvaluationRunner:
    """Run evaluations using configured models."""

    def __init__(self) -> None:
        self.models: dict[str, EvaluationModel] = {}

    def register_model(self, model: EvaluationModel) -> None:
        key = f"{model.provider.value}:{model.id}"
        self.models[key] = model

    async def evaluate(
        self,
        request: EvaluationRequest,
        model_key: Optional[str] = None,
    ) -> EvaluationResponse:
        """Run evaluation."""
        if model_key:
            model = self.models.get(model_key)
            if not model:
                raise ValueError(f"Unknown evaluation model: {model_key}")
        else:
            # Use first available
            if not self.models:
                raise ValueError("No evaluation models registered")
            model = next(iter(self.models.values()))

        return await model.route.evaluate(request)

    async def evaluate_batch(
        self,
        requests: list[EvaluationRequest],
        model_key: Optional[str] = None,
    ) -> list[EvaluationResponse]:
        """Run multiple evaluations concurrently."""
        import asyncio
        return await asyncio.gather(*[self.evaluate(r, model_key) for r in requests])


# ---------------------------------------------------------------------------
# Evaluation Result Aggregation
# ---------------------------------------------------------------------------

@dataclass
class EvaluationAggregate:
    """Aggregated evaluation results."""

    question_id: str
    question_type: QuestionType
    total_evaluations: int = 0

    # Choice aggregation
    choice_distribution: dict[str, int] = field(default_factory=dict)
    avg_confidence: Optional[float] = None

    # Score aggregation
    avg_score: Optional[float] = None
    score_std: Optional[float] = None

    # Boolean aggregation
    true_probability: Optional[float] = None

    def add_answer(self, answer: EvaluationAnswer) -> None:
        self.total_evaluations += 1
        if isinstance(answer, ChoiceAnswer):
            self.choice_distribution[answer.choice] = self.choice_distribution.get(answer.choice, 0) + 1
            if answer.confidence is not None:
                if self.avg_confidence is None:
                    self.avg_confidence = answer.confidence
                else:
                    self.avg_confidence = (self.avg_confidence * (self.total_evaluations - 1) + answer.confidence) / self.total_evaluations
        elif isinstance(answer, ScoreAnswer):
            if self.avg_score is None:
                self.avg_score = answer.score
            else:
                self.avg_score = (self.avg_score * (self.total_evaluations - 1) + answer.score) / self.total_evaluations
            if answer.confidence is not None:
                if self.avg_confidence is None:
                    self.avg_confidence = answer.confidence
                else:
                    self.avg_confidence = (self.avg_confidence * (self.total_evaluations - 1) + answer.confidence) / self.total_evaluations
        elif isinstance(answer, BooleanAnswer):
            if self.true_probability is None:
                self.true_probability = answer.probability
            else:
                self.true_probability = (self.true_probability * (self.total_evaluations - 1) + answer.probability) / self.total_evaluations

    def to_dict(self) -> dict[str, Any]:
        return {
            "question_id": self.question_id,
            "question_type": self.question_type.value,
            "total_evaluations": self.total_evaluations,
            "choice_distribution": self.choice_distribution,
            "avg_confidence": self.avg_confidence,
            "avg_score": self.avg_score,
            "score_std": self.score_std,
            "true_probability": self.true_probability,
        }


def aggregate_evaluations(
    responses: list[EvaluationResponse],
    questions: EvaluationQuestions,
) -> dict[str, EvaluationAggregate]:
    """Aggregate multiple evaluation responses."""
    aggregates = {qid: EvaluationAggregate(question_id=qid, question_type=QuestionType(q.type)) for qid, q in questions.items()}

    for response in responses:
        for qid, answer in response.answers.items():
            if qid in aggregates:
                aggregates[qid].add_answer(answer)

    return aggregates


# ---------------------------------------------------------------------------
# Example: Simple Heuristic Evaluator (for testing without API)
# ---------------------------------------------------------------------------

class HeuristicEvaluator:
    """Simple heuristic evaluator for testing (no LLM call)."""

    async def evaluate(self, request: EvaluationRequest) -> EvaluationResponse:
        """Run heuristic evaluation."""
        answers = {}

        for qid, question in request.questions.items():
            if isinstance(question, ChoiceQuestion):
                # Simple heuristic: pick first criterion
                first_choice = next(iter(question.criteria.criteria))
                answers[qid] = ChoiceAnswer(choice=first_choice, confidence=0.5)
            elif isinstance(question, ScoreQuestion):
                answers[qid] = ScoreAnswer(score=0.5, confidence=0.5)
            elif isinstance(question, BooleanQuestion):
                answers[qid] = BooleanAnswer(probability=0.5)

        return EvaluationResponse(answers=answers)


# Global instances
evaluation_runner = EvaluationRunner()
heuristic_evaluator = HeuristicEvaluator()


__all__ = [
    "EvaluationInput",
    "QuestionType",
    "ChoiceCriteria",
    "ScoreCriteria",
    "BooleanCriteria",
    "ChoiceQuestion",
    "ScoreQuestion",
    "BooleanQuestion",
    "EvaluationQuestion",
    "EvaluationQuestions",
    "ChoiceAnswer",
    "ScoreAnswer",
    "BooleanAnswer",
    "EvaluationAnswer",
    "AnswersFor",
    "answer_for",
    "EvaluationRequest",
    "EvaluationResponse",
    "EvaluationRoute",
    "EvaluationModel",
    "EvaluationTemplates",
    "EvaluationRunner",
    "EvaluationAggregate",
    "aggregate_evaluations",
    "HeuristicEvaluator",
    "evaluation_runner",
    "heuristic_evaluator",
]