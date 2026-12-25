/**
 * Phenotyping domain — canonical types.
 */

export interface Trait {
  traitDbId: string;
  traitName: string;
  entity?: string;
  attribute?: string;
  traitClass?: string;
}

export interface Scale {
  scaleDbId: string;
  scaleName: string;
  dataType?: string;
}

export interface Observation {
  observationDbId: string;
  observationVariableDbId?: string;
  value?: string;
  germplasmDbId?: string;
  studyDbId?: string;
}

export interface ObservationUnit {
  observationUnitDbId: string;
  observationUnitName: string;
  germplasmDbId?: string;
  studyDbId?: string;
}
