/**
 * Breeding data layer — BrAPI core + crossing.
 * Ownership: capabilities/breeding/data
 * Uses ApiClientCore transport, owns breeding endpoints.
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';

export class ProgramService {
  constructor(private client: ApiClientCore) {}
  getPrograms(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/programs?page=${page}&pageSize=${pageSize}`);
  }
  getProgram(programDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/programs/${programDbId}`);
  }
  createProgram(data: any) {
    return this.client.post<BrAPIResponse<any>>('/brapi/v2/programs', data);
  }
  updateProgram(programDbId: string, data: any) {
    return this.client.put<BrAPIResponse<any>>(`/brapi/v2/programs/${programDbId}`, data);
  }
  deleteProgram(programDbId: string) {
    return this.client.delete(`/brapi/v2/programs/${programDbId}`);
  }
}

export class TrialService {
  constructor(private client: ApiClientCore) {}
  getTrials(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/trials?page=${page}&pageSize=${pageSize}`);
  }
  getTrial(trialDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/trials/${trialDbId}`);
  }
  searchTrials(params?: any) {
    return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/trials', params);
  }
}

export class StudyService {
  constructor(private client: ApiClientCore) {}
  getStudies(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/studies?page=${page}&pageSize=${pageSize}`);
  }
  getStudy(studyDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/studies/${studyDbId}`);
  }
}

export class LocationService {
  constructor(private client: ApiClientCore) {}
  getLocations(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/locations?page=${page}&pageSize=${pageSize}`);
  }
  getLocation(locationDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/locations/${locationDbId}`);
  }
}

export class CrossService {
  constructor(private client: ApiClientCore) {}
  getCrosses(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/crosses?page=${page}&pageSize=${pageSize}`);
  }
  getCross(crossDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/crosses/${crossDbId}`);
  }
}

export function createBreedingDataServices(client: ApiClientCore) {
  return {
    programService: new ProgramService(client),
    trialService: new TrialService(client),
    studyService: new StudyService(client),
    locationService: new LocationService(client),
    crossService: new CrossService(client),
  };
}
