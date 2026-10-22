/**
 * Phenotyping data layer.
 * Ownership: capabilities/phenotyping/data
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';

export class ObservationService {
  constructor(private client: ApiClientCore) {}
  searchObservations(params?: any) { return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/observations', params); }
  getObservations(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/observations?page=${page}&pageSize=${pageSize}`); }
  getObservationVariables(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/variables?page=${page}&pageSize=${pageSize}`); }
}

export class ScalesService {
  constructor(private client: ApiClientCore) {}
  getScales(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/scales?page=${page}&pageSize=${pageSize}`); }
}
export const ScaleService = ScalesService;

export class TraitService {
  constructor(private client: ApiClientCore) {}
  getTraits(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/traits?page=${page}&pageSize=${pageSize}`); }
}

export class EventsService {
  constructor(private client: ApiClientCore) {}
  getEvents(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/events?page=${page}&pageSize=${pageSize}`); }
}
export const EventService = EventsService;

export class ImagesService {
  constructor(private client: ApiClientCore) {}
  searchImages(params?: any) { return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/images', params); }
}
export const ImageService = ImagesService;

export class OntologiesService {
  constructor(private client: ApiClientCore) {}
  getOntologies(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/ontologies?page=${page}&pageSize=${pageSize}`); }
}
