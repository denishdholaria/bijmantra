/**
 * Trial Service
 * Capability-owned API client for trial creation and management.
 *
 * Ownership: capabilities/plant-breeding/trials/data
 * Transport: ApiClientCore (canonical ordinary HTTP path) via the
 * platform-owned authenticated instance. No dependency on the legacy
 * `apiClient` service registry.
 *
 * Endpoint contract (BrAPI):
 * - POST /brapi/v2/trials
 * - GET  /brapi/v2/trials?page=&pageSize=
 * - GET  /brapi/v2/trials/{trialDbId}
 * Paths, methods, payloads, and `.result` unwrapping are unchanged from the
 * previous implementation — this is an ownership/transport convergence,
 * not an endpoint redesign.
 */

import { ApiClientCore } from "@/lib/api/core/client";
import { platformTransport } from "@/platform/auth/transport";
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';
import type { TrialFormData, TrialResponse } from './types';

export class TrialService {
  constructor(private client: ApiClientCore) {}

  /**
   * Create a new trial
   */
  async createTrial(data: TrialFormData): Promise<TrialResponse> {
    const response = await this.client.post<BrAPIResponse<TrialResponse>>('/brapi/v2/trials', data);
    return (response.result as unknown as TrialResponse);
  }

  /**
   * Get trial by ID
   */
  async getTrial(trialDbId: string): Promise<TrialResponse> {
    const response = await this.client.get<BrAPIResponse<TrialResponse>>(`/brapi/v2/trials/${trialDbId}`);
    return response.result as TrialResponse;
  }

  /**
   * Get list of trials
   */
  async getTrials(page = 0, pageSize = 20): Promise<BrAPIListResponse<TrialResponse>> {
    return this.client.get<BrAPIListResponse<TrialResponse>>(`/brapi/v2/trials?page=${page}&pageSize=${pageSize}`);
  }
}

// Capability-owned service instance on the platform-owned canonical
// transport (credentials mirror the auth store lifecycle). Existing
// consumers (`trialService.*`) are unchanged.
export const trialService = new TrialService(platformTransport);
