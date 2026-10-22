/**
 * Germplasm domain — canonical frontend types for the Germplasm capability.
 *
 * Ownership: capabilities/germplasm
 * Purpose: Single source of truth for germplasm concepts within the frontend.
 * Re-exports and extends BrAPI-derived types where appropriate but remains
 * capability-owned. Other capabilities must import via the public boundary
 * `@/capabilities/germplasm` rather than deep-importing this file.
 */

export interface Germplasm {
  germplasmDbId: string;
  germplasmName: string;
  accessionNumber?: string;
  commonCropName: string;
  genus?: string;
  species?: string;
  subtaxa?: string;
  pedigree?: string;
  seedSource?: string;
  biologicalStatusOfAccessionCode?: string | number;
  countryOfOriginCode?: string;
  synonyms?: string[];
  typeOfGermplasmStorageCode?: string[];
  acquisitionDate?: string;
  defaultDisplayName?: string;
  germplasmType?: string;
  germplasmPUI?: string;
  instituteCode?: string;
  instituteName?: string;
  documentationURL?: string;
}

export interface GermplasmListParams {
  page?: number;
  pageSize?: number;
  search?: string;
}

export interface GermplasmCollectionRef {
  id: string;
  name: string;
  description: string;
  type: string;
  accession_count: number;
  species: string[];
  curator: string;
  updated_at: string;
  status: string;
}

export interface ComparisonGermplasm {
  id: string;
  name: string;
  accession: string;
  species: string;
  origin: string;
  pedigree: string;
  traits: Record<string, number | string>;
  markers: Record<string, string>;
  status: 'active' | 'archived' | 'candidate';
}

export interface ComparisonTrait {
  id: string;
  name: string;
  unit: string;
  type?: 'numeric' | 'categorical';
  optimal_range?: [number, number];
  higher_is_better: boolean;
  best?: { value: string | number; entry_id: string };
}

export interface ComparisonResult {
  entries: ComparisonGermplasm[];
  traits: ComparisonTrait[];
  markers?: Array<{ name: string; values: Record<string, boolean> }>;
  recommendations?: string[];
  summary?: {
    best_overall: string;
    recommendations: string[];
  };
}

export interface GermplasmSearchResult {
  id: string;
  name: string;
  accession: string;
  species: string;
  subspecies?: string;
  origin: string;
  traits: string[];
  status: string;
  collection: string;
  year?: number;
}

export interface GermplasmSearchFilters {
  species: string[];
  origins: string[];
  collections: string[];
  traits: string[];
}

export interface PedigreeNode {
  id: string;
  name?: string;
  type?: string;
  generation?: number;
  sire?: PedigreeNode;
  dam?: PedigreeNode;
}

export interface PedigreeStats {
  n_individuals: number;
  n_founders: number;
  n_generations: number;
  avg_inbreeding: number;
  max_inbreeding: number;
  completeness_index: number;
}

export interface Cross {
  crossDbId: string;
  crossName: string;
  crossType: string;
  parent1DbId?: string;
  parent1?: {
    germplasmDbId: string;
    germplasmName: string;
  };
  parent2DbId?: string;
  parent2?: {
    germplasmDbId: string;
    germplasmName: string;
  };
  crossingProjectDbId?: string;
  pollinationTimeStamp?: string;
  status?: 'planned' | 'successful' | 'failed' | 'pending';
  crossingDate?: string;
  crossAttributes?: Record<string, any>;
  plannedCrossDbId?: string;
}
