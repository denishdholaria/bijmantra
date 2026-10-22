/**
 * Breeding domain — canonical types for breeding capability.
 * Ownership: capabilities/breeding/domain
 * Other capabilities import via public boundary, not deep.
 */

export interface Program {
  programDbId: string;
  programName: string;
  abbreviation?: string;
  commonCropName?: string;
  leadPerson?: string;
  objective?: string;
}

export interface Trial {
  trialDbId: string;
  trialName: string;
  programDbId?: string;
  locationDbId?: string;
  trialType?: string;
  startDate?: string;
  endDate?: string;
}

export interface Study {
  studyDbId: string;
  studyName: string;
  trialDbId?: string;
  locationDbId?: string;
  studyType?: string;
  // OBSERVED: returned by the study read endpoints and rendered by
  // StudyDetail / Studies list (previously hidden behind `any`).
  studyDescription?: string;
  trialName?: string;
  locationName?: string;
  seasons?: string[];
  startDate?: string;
  endDate?: string;
  active?: boolean;
}

/**
 * Study record as owned by the trial/study cell (frozen contract
 * `platform/boundary-trial/openapi/trial-v1.json`). This is the truthful
 * persisted shape: a curator-assigned `code` unique per tenant, opaque
 * UUIDv7 component refs (existence-gated in-tenant, never joined), and
 * bounded layout refs. The cell registry is append-only — there is no
 * lifecycle field, no start/end date, and no in-place mutation.
 */
export interface StudyRecord {
  studyDbId: string;
  code: string;
  studyName: string;
  trialDbId: string;
  locationDbId: string;
  seasonDbId: string;
  studyType?: string;
  studyDescription?: string;
  layoutRefs: string[];
  replayed: boolean;
}

export interface StudyCreateInput {
  code: string;
  studyName: string;
  trialDbId: string;
  locationDbId: string;
  seasonDbId: string;
  studyType?: string;
  studyDescription?: string;
  layoutRefs?: string[];
}

export interface Location {
  locationDbId: string;
  locationName: string;
  locationType?: string;
  countryCode?: string;
  coordinateDescription?: string;
  coordinates?: {
    geometry?: {
      coordinates: number[];
      type: string;
    };
  };
}

export interface Cross {
  crossDbId: string;
  crossName: string;
  crossType: string;
  parent1DbId?: string;
  parent2DbId?: string;
  crossingProjectDbId?: string;
  status?: 'planned' | 'successful' | 'failed' | 'pending';
}

export type { Germplasm } from '@/capabilities/plant-breeding/germplasm';
