import { ApiClientCore } from "@/lib/api/core/client";
import { BrAPIListResponse, BrAPIResponse } from "./genotyping-results";
import type { Reference, ReferenceSet } from "./references";

export type MapKind = 'Genetic' | 'Physical';
export type CoordinateUnit = 'bp' | 'cM';

export interface CatalogMap {
  mapDbId: string;
  mapName: string;
  mapPUI: string;
  commonCropName: string;
  scientificName?: string;
  type: MapKind;
  unit: CoordinateUnit;
  linkageGroupCount: number;
  markerCount?: number;
  additionalInfo: {
    referenceSetDbId?: string;
    referenceSetName?: string;
    assemblyPUI?: string;
    sourceReportURI?: string;
    sourceReportSHA256?: string;
    coordinateOrigin: number;
    accessScope: 'platform' | 'organization' | 'shared';
  };
}

export interface CatalogLinkageGroup {
  linkageGroupName: string;
  markerCount?: number;
  maxPosition?: number;
  additionalInfo: { referenceDbId?: string; coordinateLimit: number; unit: CoordinateUnit };
}

export interface CatalogMarker {
  position?: number;
  mapDbId: string;
  mapName: string;
  linkageGroupName: string;
  variantDbId: string;
  variantName: string;
  additionalInfo: { markerPositionDbId: string; coordinate: number; unit: CoordinateUnit; referenceDbId?: string };
}

export interface NewCatalogMap {
  name: string;
  map_pui: string;
  common_crop_name: string;
  map_type: MapKind;
  unit: CoordinateUnit;
  reference_set_id?: string;
  source_uri?: string;
  source_sha256?: string;
  groups: { name: string; reference_id?: string; max_position?: number }[];
}

export class GenomicMapService {
  constructor(private client: ApiClientCore) {}

  // ============ References ============

  async getReferences(params?: {
    referenceDbId?: string;
    referenceSetDbId?: string;
    accession?: string;
    md5checksum?: string;
    isDerived?: boolean;
    minLength?: number;
    maxLength?: number;
    page?: number;
    pageSize?: number;
  }) {
    const searchParams = new URLSearchParams();
    if (params?.referenceDbId)
      searchParams.append("referenceDbId", params.referenceDbId);
    if (params?.referenceSetDbId)
      searchParams.append("referenceSetDbId", params.referenceSetDbId);
    if (params?.accession) searchParams.append("accession", params.accession);
    if (params?.md5checksum)
      searchParams.append("md5checksum", params.md5checksum);
    if (params?.isDerived !== undefined)
      searchParams.append("isDerived", String(params.isDerived));
    if (params?.minLength !== undefined)
      searchParams.append("minLength", String(params.minLength));
    if (params?.maxLength !== undefined)
      searchParams.append("maxLength", String(params.maxLength));
    if (params?.page !== undefined)
      searchParams.append("page", String(params.page));
    if (params?.pageSize)
      searchParams.append("pageSize", String(params.pageSize));
    return this.client.get<BrAPIListResponse<Reference>>(
      `/brapi/v2/references?${searchParams}`
    );
  }

  async getReference(referenceDbId: string) {
    return this.client.get<BrAPIResponse<Reference>>(
      `/brapi/v2/references/${referenceDbId}`
    );
  }

  async getReferenceBases(
    referenceDbId: string,
    params?: { start?: number; end?: number }
  ) {
    const searchParams = new URLSearchParams();
    if (params?.start !== undefined)
      searchParams.append("start", String(params.start));
    if (params?.end !== undefined)
      searchParams.append("end", String(params.end));
    return this.client.get<BrAPIResponse<{ sequence?: string; offset?: number; nextPageToken?: string }>>(
      `/brapi/v2/references/${referenceDbId}/bases?${searchParams}`
    );
  }

  // ============ ReferenceSets ============

  async getReferenceSets(params?: {
    referenceSetDbId?: string;
    accession?: string;
    assemblyPUI?: string;
    md5checksum?: string;
    isDerived?: boolean;
    page?: number;
    pageSize?: number;
  }) {
    const searchParams = new URLSearchParams();
    if (params?.referenceSetDbId)
      searchParams.append("referenceSetDbId", params.referenceSetDbId);
    if (params?.accession) searchParams.append("accession", params.accession);
    if (params?.assemblyPUI)
      searchParams.append("assemblyPUI", params.assemblyPUI);
    if (params?.md5checksum)
      searchParams.append("md5checksum", params.md5checksum);
    if (params?.isDerived !== undefined)
      searchParams.append("isDerived", String(params.isDerived));
    if (params?.page !== undefined)
      searchParams.append("page", String(params.page));
    if (params?.pageSize)
      searchParams.append("pageSize", String(params.pageSize));
    return this.client.get<BrAPIListResponse<ReferenceSet>>(
      `/brapi/v2/referencesets?${searchParams}`
    );
  }

  async getReferenceSet(referenceSetDbId: string) {
    return this.client.get<BrAPIResponse<ReferenceSet>>(
      `/brapi/v2/referencesets/${referenceSetDbId}`
    );
  }

  // ============ Maps ============

  async getMaps(params?: {
    mapDbId?: string;
    mapPUI?: string;
    scientificName?: string;
    commonCropName?: string;
    type?: string;
    programDbId?: string;
    trialDbId?: string;
    studyDbId?: string;
    page?: number;
    pageSize?: number;
  }) {
    const searchParams = new URLSearchParams();
    if (params?.mapDbId) searchParams.append("mapDbId", params.mapDbId);
    if (params?.mapPUI) searchParams.append("mapPUI", params.mapPUI);
    if (params?.scientificName)
      searchParams.append("scientificName", params.scientificName);
    if (params?.commonCropName)
      searchParams.append("commonCropName", params.commonCropName);
    if (params?.type) searchParams.append("type", params.type);
    if (params?.programDbId)
      searchParams.append("programDbId", params.programDbId);
    if (params?.trialDbId) searchParams.append("trialDbId", params.trialDbId);
    if (params?.studyDbId) searchParams.append("studyDbId", params.studyDbId);
    if (params?.page !== undefined)
      searchParams.append("page", String(params.page));
    if (params?.pageSize)
      searchParams.append("pageSize", String(params.pageSize));
    return this.client.get<BrAPIListResponse<CatalogMap>>(
      `/brapi/v2/maps?${searchParams}`
    );
  }

  async getMap(mapDbId: string) {
    return this.client.get<BrAPIResponse<CatalogMap>>(`/brapi/v2/maps/${encodeURIComponent(mapDbId)}`);
  }

  async getMapLinkageGroups(
    mapDbId: string,
    params?: { page?: number; pageSize?: number }
  ) {
    const searchParams = new URLSearchParams();
    if (params?.page !== undefined)
      searchParams.append("page", String(params.page));
    if (params?.pageSize)
      searchParams.append("pageSize", String(params.pageSize));
    return this.client.get<BrAPIListResponse<CatalogLinkageGroup>>(
      `/brapi/v2/maps/${encodeURIComponent(mapDbId)}/linkagegroups?${searchParams}`
    );
  }

  async createMap(data: NewCatalogMap) {
    return this.client.post<{ id: string; name: string }>("/api/v2/genotyping/genome-maps/managed", data);
  }

  async getLegacyMaps() {
    return this.client.get<{ id: string; name: string }[]>("/api/v2/genotyping/genome-maps/legacy");
  }

  async registerMarker(map: string, data: { variant_id: string; linkage_group: string; position: number; unit: CoordinateUnit }) {
    return this.client.post<{ id: string }>(`/api/v2/genotyping/genome-maps/${encodeURIComponent(map)}/marker-positions`, data);
  }

  async markerVariants() {
    return this.client.get<{ id: string; name: string; variant_set_id?: string }[]>("/api/v2/genotyping/variants");
  }

  async updateMap(mapDbId: string, data: Record<string, unknown>) {
    return this.client.put<BrAPIResponse<CatalogMap>>(
      `/brapi/v2/maps/${mapDbId}`,
      data
    );
  }

  async deleteMap(mapDbId: string) {
    return this.client.delete<BrAPIResponse<null>>(`/brapi/v2/maps/${mapDbId}`);
  }

  // ============ Marker Positions ============

  async getMarkerPositions(params?: {
    mapDbId?: string;
    linkageGroupName?: string;
    variantDbId?: string;
    minPosition?: number;
    maxPosition?: number;
    page?: number;
    pageSize?: number;
  }) {
    const searchParams = new URLSearchParams();
    if (params?.mapDbId) searchParams.append("mapDbId", params.mapDbId);
    if (params?.linkageGroupName)
      searchParams.append("linkageGroupName", params.linkageGroupName);
    if (params?.variantDbId)
      searchParams.append("variantDbId", params.variantDbId);
    if (params?.minPosition !== undefined)
      searchParams.append("minPosition", String(params.minPosition));
    if (params?.maxPosition !== undefined)
      searchParams.append("maxPosition", String(params.maxPosition));
    if (params?.page !== undefined)
      searchParams.append("page", String(params.page));
    if (params?.pageSize)
      searchParams.append("pageSize", String(params.pageSize));
    return this.client.get<BrAPIListResponse<CatalogMarker>>(
      `/brapi/v2/markerpositions?${searchParams}`
    );
  }
}
