/**
 * Genotyping — BrAPI-Genotyping data (moved from api/genotyping)
 * Ownership: capabilities/plant-breeding/genotyping/data
 */

export interface BrAPIResponse<T> {
  metadata: {
    pagination: {
      currentPage: number;
      pageSize: number;
      totalCount: number;
      totalPages: number;
    };
    status: any[];
    datafiles: any[];
  };
  result: {
    data: T[];
  };
}

export interface Marker {
  markerDbId: string;
  defaultDisplayName: string;
  markerName: string;
  markerType: string;
  refAlt?: any;
  synonyms?: any;
  analysisMethods?: any;
}

export interface GenomicMap {
  mapDbId: string;
  mapName: string;
  type: string;
  linkageGroupCount?: number;
  markerCount?: number;
  publishedDate?: string;
}

export const GenotypingService = {
  getMarkers: async (params: any = {}) => {
    const { apiClient } = await import('@/lib/api-client');
    return apiClient.get<BrAPIResponse<Marker>>('/brapi/v2/markers');
  },
  getMaps: async (params: any = {}) => {
    const { apiClient } = await import('@/lib/api-client');
    return apiClient.get<BrAPIResponse<GenomicMap>>('/brapi/v2/maps');
  },
};
