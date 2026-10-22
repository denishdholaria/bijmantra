/**
 * Knowledge domain — FAIR and Knowledge Graph invariants.
 * Ownership: capabilities/knowledge/domain
 */

export interface KnowledgeEdge {
  id: string;
  source: string;
  target: string;
  relationship: string;
  provenance?: string;
}

export interface FairMetadata {
  id: string;
  asset_type: string;
  connector_key: string;
  status: string;
}

export interface FederatedAsset {
  id: string;
  asset_kind: string;
  connector_key: string;
  fair_metadata?: FairMetadata;
}

export type KnowledgeGraphFacetMap = Record<string, number>;
