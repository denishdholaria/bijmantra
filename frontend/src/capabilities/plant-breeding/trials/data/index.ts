/**
 * Trials data layer — adapters for trial design/network/planning.
 * Ownership: capabilities/trials/data
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';

export class TrialDesignService {
  constructor(private client: ApiClientCore) {}
  getDesigns() { return this.client.get<{ designs: any[] }>('/api/v2/trial-design/designs').then(r => r.designs); }
  generateRCBD(data: any) { return this.client.post('/api/v2/trial-design/rcbd', data); }
  generateAlphaLattice(data: any) { return this.client.post('/api/v2/trial-design/alpha-lattice', data); }
}

export class TrialNetworkService {
  constructor(private client: ApiClientCore) {}
  getNetworks() { return this.client.get<BrAPIListResponse<any>>('/brapi/v2/trial-network'); }
  searchNetworks(params?: any) { return this.client.post<BrAPIListResponse<any>>('/brapi/v2/search/trial-network', params); }
}

export class TrialSummaryService {
  constructor(private client: ApiClientCore) {}
  getSummary(trialDbId: string) { return this.client.get<BrAPIResponse<any>>(`/brapi/v2/trials/${trialDbId}/summary`); }
  exportSummary(trialDbId: string) { return this.getSummary(trialDbId); }
  getTrialSummary(trialDbId: string) { return this.getSummary(trialDbId); }
}

export class StabilityAnalysisService {
  constructor(private client: ApiClientCore) {}
  getVarieties(params?: Record<string, string | number>) {
    const query = params ? new URLSearchParams(Object.entries(params).map(([key, value]) => [key, String(value)])) : null
    return this.client.get<{ varieties: any[] }>(`/api/v2/stability/varieties${query?.size ? `?${query}` : ''}`)
  }
  getMethods() {
    return this.client.get<{ methods: Array<{ id: string; name: string; year: number; type: string }> }>(
      '/api/v2/stability/methods',
    )
  }
  getRecommendations() {
    return this.client.get<{ recommendations: Record<string, unknown> }>(
      '/api/v2/stability/recommendations',
    )
  }
  getComparison() {
    return this.client.get<{
      comparison: any[]
      correlation_matrix: Record<string, unknown>
    }>('/api/v2/stability/comparison')
  }
  analyze(data: { variety_ids: string[]; methods: string[] }) {
    return this.client.post<{ variety_count: number }>('/api/v2/stability/analyze', data)
  }
}

export function createTrialsDataServices(client: ApiClientCore) {
  return {
    trialDesignService: new TrialDesignService(client),
    trialNetworkService: new TrialNetworkService(client),
    trialSummaryService: new TrialSummaryService(client),
    stabilityAnalysisService: new StabilityAnalysisService(client),
  };
}
