# Breeding Division — Ownership Classification Gate

> **Date:** 2026-08-21  
> **Source:** `divisions/breeding/*:1` (32 files)  
> **Target:** `plant-breeding/{breeding-workflows,trials}` per `CAPABILITY_HIERARCHY.md:1`

## Decision

| Source | Target | Rationale |
|---|---|---|
| `cross-planning/*` (CrossPlanForm, PedigreeTree, hooks, services) | `plant-breeding/breeding-workflows/cross-planning` | Cross planning is breeding workflow (crosses/pedigree), primary invariant is **cross** lifecycle. |
| `crosses/*` (CrossesPage, CrossManagementPanel) | `plant-breeding/breeding-workflows/crosses` | Cross management is breeding workflow. |
| `goals/BreedingGoalsPage.tsx` | `plant-breeding/breeding-workflows/goals` | Breeding goals is workflow. |
| `history/BreedingHistoryPage.tsx` | `plant-breeding/breeding-workflows/history` | History is workflow. |
| `services/trialService.ts` | `plant-breeding/trials/data/trialService` | Trial service is **trials** (BrAPI-Core). |
| `trials/*` (TrialCreationForm, types) | `plant-breeding/trials` | Trials is BrAPI-Core Trials. |

## Action

Move **clear** files preserving relative structure within subfeature (e.g., `cross-planning/hooks/useCreateCrossPlan.ts:1` keeps relative `from '../services/crossPlanningService:1'` if both moved together to `breeding-workflows/cross-planning`).
Preserve ambiguous files (none identified — all clear) — no shim needed beyond moved files.

## Verification

Build + `check:boundaries:1` after each subfeature move. No bulk `from '../' → '@/` rewrite; keep relative within subfeature.
