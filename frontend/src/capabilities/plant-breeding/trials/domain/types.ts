/**
 * Trials domain — canonical types.
 * Ownership: capabilities/trials/domain
 */

export interface TrialDesign {
  designType: string;
  nGenotypes: number;
  nBlocks: number;
  totalPlots: number;
  layout: unknown[];
  fieldLayout: unknown;
}

export interface TrialNetworkEntry {
  trialDbId: string;
  trialName: string;
  locationDbId: string;
  environment: string;
  season: string;
}

export interface TrialSummary {
  trialDbId: string;
  traitCount: number;
  observationCount: number;
  meanYield: number;
}

export interface StabilityVariety {
  id: string;
  name: string;
  mean_yield: number;
  stability_rank: number;
  recommendation: string;
}
