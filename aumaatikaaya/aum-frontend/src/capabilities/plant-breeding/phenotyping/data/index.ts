/**
 * Phenotyping data layer.
 * Ownership: capabilities/phenotyping/data
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse } from '@/lib/api/core/types';

export class ObservationService {
  constructor(private client: ApiClientCore) {}
  searchObservations(params?: any) { return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/observations', params); }
  getObservations(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/observations?page=${page}&pageSize=${pageSize}`); }
  getObservationVariables(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/variables?page=${page}&pageSize=${pageSize}`); }
  getObservationVariable(id: any) { return this.client.get(`/brapi/v2/variables/${id}`); }
  deleteObservationVariable(id: any) { return this.client.delete(`/brapi/v2/variables/${id}`); }
  updateObservationVariable(id: any, data: any) { return this.client.put(`/brapi/v2/variables/${id}`, data); }
  createObservationVariable(data: any) { return this.client.post('/brapi/v2/variables', data); }
}

export class ScalesService {
  constructor(private client: ApiClientCore) {}
  getScales(params?: any) { const page = params?.page ?? 0; const pageSize = params?.pageSize ?? 100; return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/scales?page=${page}&pageSize=${pageSize}`); }
  deleteScale(id: any) { return this.client.delete(`/brapi/v2/scales/${id}`); }
}
export const ScaleService = ScalesService;

export class TraitService {
  constructor(private client: ApiClientCore) {}
  getTraits(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/traits?page=${page}&pageSize=${pageSize}`); }
}

export class EventsService {
  constructor(private client: ApiClientCore) {}
  getEvents(page=0, pageSize=100) { return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/events?page=${page}&pageSize=${pageSize}`); }
  createEvent(data: any) { return this.client.post('/brapi/v2/events', data); }
}
export const EventService = EventsService;

interface BrAPIImageMetadata {
  imageDbId: string;
  observationUnitDbId?: string | null;
  imageFileSize?: number | null;
  imageWidth?: number | null;
  imageHeight?: number | null;
  mimeType?: string | null;
}

export class ImagesService {
  constructor(private client: ApiClientCore) {}
  searchImages(params?: any) { return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/images', params); }
  async supportsImageReads(signal: AbortSignal) {
    const info = await this.client.get<{ result: { calls: { service: string; methods: string[] }[] } }>(
      '/brapi/v2/serverinfo', { signal },
    );
    return info.result.calls.some(call => call.service === 'images' && call.methods.includes('GET'));
  }
  getImages(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<BrAPIImageMetadata>>(`/brapi/v2/images?page=${page}&pageSize=${pageSize}`);
  }
  uploadImageFile(file: any) { return this.client.post('/brapi/v2/images/upload', file); }
  createImage(data: any) { return this.client.post('/brapi/v2/images', data); }
}
export const ImageService = ImagesService;

export class OntologiesService {
  constructor(private client: ApiClientCore) {}
  getOntologies(params?: any) { const page = params?.page ?? 0; const pageSize = params?.pageSize ?? 100; return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/ontologies?page=${page}&pageSize=${pageSize}`); }
  createOntology(data: any) { return this.client.post('/brapi/v2/ontologies', data); }
  getFormulas() { return this.client.get('/brapi/v2/ontologies/formulas'); }
  calculateFormula(data: any) { return this.client.post('/brapi/v2/ontologies/calculate', data); }
}
