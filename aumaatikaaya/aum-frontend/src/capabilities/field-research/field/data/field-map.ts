/**
 * Field Map — data layer for the /field-map feature.
 *
 * Ownership: capabilities/field-research/field (ADR-004 §E, R7 D-F1/F2)
 * Backend: backend/app/api/bijmantra/field/field_map.py
 * Endpoints: GET /field-map/fields, GET /field-map/fields/{id}, GET /field-map/fields/{id}/plots, GET /field-map/summary
 *
 * Distinct from:
 *  - BrAPI Field/Plot at domain/types.ts (fieldDbId) — kept per operator E1 decision
 *  - Agronomy Field at domain/agronomyTypes.ts (operational field, area/coordinates)
 *  - Spatial analysis view models at ui/pages/SpatialAnalysis.tsx
 *
 * Layer: data / API transport DTO mapping. No UI concerns.
 */

import type { ApiClientCore } from '@/lib/api/core/client';

/** Field-map list item — maps to Location + Trial count. Backend: _location_to_field(). */
export interface FieldMapField {
  id: string;
  name: string;
  locationType?: string | null;
  country?: string | null;
  trials: number;
}

/** Plot (observation unit) within a field via its studies. Backend: get_field_plots(). */
export interface FieldMapPlot {
  id: string;
  name: string;
  observationUnitDbId?: string | null;
  studyId?: string | null;
  positionX?: number | null;
  positionY?: number | null;
  entryType?: string | null;
  observationLevel?: string | null;
}

/** Summary statistics for field map. Backend: get_field_map_summary(). */
export interface FieldMapSummary {
  total_fields: number;
  total_trials: number;
  total_plots: number;
}

/** Paginated envelope mirroring backend shape for fields. */
export interface FieldMapFieldsResponse {
  data: FieldMapField[];
  total: number;
  page: number;
  page_size: number;
}

/** Paginated envelope for plots. */
export interface FieldMapPlotsResponse {
  data: FieldMapPlot[];
  total: number;
  page: number;
  page_size: number;
}

export interface FieldMapFieldsParams {
  search?: string;
  page?: number;
  page_size?: number;
}

export interface FieldMapPlotsParams {
  page?: number;
  page_size?: number;
}

export class FieldMapService {
  constructor(private client: ApiClientCore) {}

  async getFields(params?: FieldMapFieldsParams): Promise<FieldMapFieldsResponse> {
    const searchParams = new URLSearchParams();
    if (params?.search) searchParams.set('search', params.search);
    if (params?.page) searchParams.set('page', String(params.page));
    if (params?.page_size) searchParams.set('page_size', String(params.page_size));
    const qs = searchParams.toString();
    return this.client.get<FieldMapFieldsResponse>(`/api/v2/field-map/fields${qs ? `?${qs}` : ''}`);
  }

  /** Convenience: return unwrapped array + total for callers that previously expected Field[] */
  async listFields(params?: FieldMapFieldsParams): Promise<FieldMapFieldsResponse> {
    return this.getFields(params);
  }

  async getField(fieldId: string): Promise<FieldMapField> {
    return this.client.get<FieldMapField>(`/api/v2/field-map/fields/${fieldId}`);
  }

  async getPlots(fieldId: string, params?: FieldMapPlotsParams): Promise<FieldMapPlotsResponse> {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', String(params.page));
    if (params?.page_size) searchParams.set('page_size', String(params.page_size));
    const qs = searchParams.toString();
    return this.client.get<FieldMapPlotsResponse>(`/api/v2/field-map/fields/${fieldId}/plots${qs ? `?${qs}` : ''}`);
  }

  async getSummary(): Promise<FieldMapSummary> {
    return this.client.get<FieldMapSummary>('/api/v2/field-map/summary');
  }
}
