# Seasonal Intelligence — Living Orrery

## Purpose

An interactive, time-centred explanatory instrument for agricultural systems. The central metaphor is astronomical and horological: recurring celestial rhythms, local seasons, management timing, crop development, environmental pressure, and outcomes are linked, but they operate at different time scales.

This capability exists to make those relationships explorable. It is not a dashboard replacement and is not itself a forecast, crop model, pest diagnostic, or recommendation engine.

## Ownership boundary

**This capability owns**
- the Living Orrery's presentation and user interaction;
- the seasonal-story navigation and selected-time state;
- explanatory descriptions of cross-domain relationships;
- the user-facing evidence and provenance affordances.

**It does not own**
- astronomical ephemerides or calculated Sun/Moon position;
- location, weather, climate normals, or soil measurements;
- crop, genotype, phenology, trial, sowing, or field-operation records;
- pest observations, pest population models, disease diagnoses, or management prescriptions;
- yield records, prediction models, or causal inference.

Those facts remain the responsibility of their source capabilities. Later integration MUST use typed published contracts and preserve source identity, observation time, units, method/version, missingness, and uncertainty where those concepts apply. Do not fetch source internals or shared tables.

## First vertical slice

- Public route: `/seasonal-intelligence`
- UI: `ui/LivingOrrery.tsx`
- Styles: `ui/living-orrery.css`
- Presentation model: `domain/model.ts`
- Manifest: `manifest.ts`
- Explicit composition: `src/config/capabilities.ts` and `src/app/composition/capabilities.ts`

The initial slice uses **explicitly illustrative** explanatory data. It makes no live data requests and shows "No live source is connected". Values are narrative labels, not measured values. Do not remove this distinction until source-backed data and evidence metadata are connected and verified.

## Core interaction

1. Select a node to inspect its meaning and adjacent relationships.
2. Move through five conceptual phases of a season.
3. Open Relations to inspect the explanation for each proposed connection.
4. Return to the instrument or reset the current view.

A link is not proof of causality. The time view is conceptual, not an astronomical calendar or location-specific crop schedule.

## Scientific integrity

The eventual source-backed version should distinguish:
- measured observations;
- derived quantities and their formulas;
- model outputs and their method/version;
- hypotheses or explanatory relationships;
- missing, stale, or unavailable data.

Never infer that weather alone proves pest occurrence, that a celestial cycle directly determines local crop performance, or that a selected sowing date guarantees yield. Crop responses are conditional on crop and genotype, geography, management, soil, the realised sequence of environmental conditions, and biological interactions.

Before adding calculation, recommendation, or prediction behaviour, record authoritative scientific sources, exact conventions/formula, assumptions, limits, validation data, and method-to-code traceability according to `.ai/skills/BIJMANTRA-SCIENTIFIC-REFERENCE-TRACEABILITY.md`.

## Accessibility and operation

- Nodes must be operable by pointer and keyboard.
- Keep visible explanatory labels and textual equivalents to visual relationships.
- Respect `prefers-reduced-motion`.
- The static instrument and navigation should remain useful without animation.
- A regular detailed view remains the route for users who prefer conventional information presentation.

## Verification target

From `aumaatikaaya/aum-frontend`, use the repository's documented Bun commands:
`bun run typecheck`, `bun run lint`, `bun run test:run`, `bun run check:boundaries`, and `bun run build`.

This patch was created through the GitHub repository connector; the local Bun toolchain was not run here. Do not describe those checks as passed until executed in a checkout.
