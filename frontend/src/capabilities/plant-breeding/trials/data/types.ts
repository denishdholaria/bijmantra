/**
 * Trials — data-layer DTOs for trial creation.
 * Ownership: capabilities/plant-breeding/trials/data (ADR-004 §N, E5)
 * Canonical for TrialFormData/TrialResponse. UI state stays in ui/.
 * Distinct from:
 *  - trials/domain/types.ts TrialDesign (experimental design)
 *  - trials/data trial-planning PlannedTrial (planning/scheduling)
 */

export interface TrialFormData {
  trialName: string;
  trialDescription?: string;
  trialType?: string;
  programDbId?: string;
  startDate?: string;
  endDate?: string;
  active?: boolean;
  commonCropName?: string;
}

export interface TrialResponse {
  trialDbId: string;
  trialName: string;
  trialDescription?: string;
  trialType?: string;
  programDbId?: string;
  programName?: string;
  startDate?: string;
  endDate?: string;
  active?: boolean;
  commonCropName?: string;
  additionalInfo?: Record<string, unknown>;
}
