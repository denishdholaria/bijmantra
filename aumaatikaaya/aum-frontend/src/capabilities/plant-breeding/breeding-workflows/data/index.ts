/**
 * Breeding data layer — BrAPI core + crossing.
 * Ownership: capabilities/breeding/data
 * Uses ApiClientCore transport, owns breeding endpoints.
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';

export interface ProgramFormData {
  programName: string;
  abbreviation: string;
  objective: string;
}

function programPayload(data: ProgramFormData) {
  return {
    name: data.programName.trim(),
    abbreviation: data.abbreviation.trim() || undefined,
    objective: data.objective.trim() || undefined,
  };
}

interface ProgramOption {
  programDbId: string;
  programName: string;
}

export class ProgramService {
  constructor(private client: ApiClientCore) {}
  getPrograms(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/programs?page=${page}&pageSize=${pageSize}`);
  }
  getProgram(programDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/programs/${programDbId}`);
  }
  async getProgramOptions(signal: AbortSignal): Promise<ProgramOption[]> {
    const options: ProgramOption[] = [];
    let totalPages = 1;
    for (let page = 0; page < totalPages; page += 1) {
      const response = await this.client.get<BrAPIListResponse<ProgramOption>>(
        `/brapi/v2/programs?page=${page}&pageSize=1000`,
        { signal },
      );
      options.push(...response.result.data);
      totalPages = response.metadata.pagination.totalPages;
    }
    return options;
  }
  createProgram(data: ProgramFormData) {
    return this.client.post<{ id: string; name: string }>('/api/v2/core/programs', programPayload(data));
  }
  updateProgram(programDbId: string, data: ProgramFormData) {
    return this.client.put<{ id: string; name: string }>(
      `/api/v2/core/programs/${encodeURIComponent(programDbId)}`,
      programPayload(data),
    );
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
  createLocation(data: any) { return this.client.post('/brapi/v2/locations', data); }
  updateLocation(id: string, data: any) { return this.client.put(`/brapi/v2/locations/${id}`, data); }
  deleteLocation(id: string) { return this.client.delete(`/brapi/v2/locations/${id}`); }
}

export class CrossService {
  constructor(private client: ApiClientCore) {}
  getCrosses(page = 0, pageSize = 100) {
    return this.client.get<BrAPIListResponse<any>>(`/brapi/v2/crosses?page=${page}&pageSize=${pageSize}`);
  }
  getCross(crossDbId: string) {
    return this.client.get<BrAPIResponse<any>>(`/brapi/v2/crosses/${crossDbId}`);
  }
  getPedigree(id: string) { return this.client.get(`/brapi/v2/crosses/${id}/pedigree`); }
  getCrossStats() { return this.client.get('/api/v2/breeding/crosses/stats'); }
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
