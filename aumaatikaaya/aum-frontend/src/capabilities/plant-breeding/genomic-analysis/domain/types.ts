/**
 * Genomics domain — canonical types.
 */

export interface GenomicSelectionModel {
  modelId: string;
  trait: string;
  accuracy: number;
}

export interface QTL {
  qtlId: string;
  chromosome: string;
  position: number;
  lod: number;
  trait: string;
}

export interface GWASResult {
  marker: string;
  pValue: number;
  trait: string;
}
