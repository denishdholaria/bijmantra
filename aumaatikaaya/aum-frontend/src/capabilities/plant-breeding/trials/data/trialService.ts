/**
 * Trial Service
 * Capability-owned API client for trial creation and management.
 *
 * Ownership: capabilities/plant-breeding/trials/data
 * Transport: ApiClientCore (canonical ordinary HTTP path) via the
 * platform-owned authenticated instance. No dependency on the legacy
 * `apiClient` service registry.
 *
 * Trial creation uses the application REST API. Lists and details use BrAPI.
 */

import { ApiClientCore } from "@/lib/api/core/client";
import { platformTransport } from "@/platform/auth/transport";
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';
import type { TrialFormData, TrialResponse } from './types';

interface TrialRecord {
  id: string;
  name: string;
  description: string | null;
  trial_type: string | null;
  program_id: string | null;
  program_name: string | null;
  start_date: string | null;
  end_date: string | null;
  active: boolean | null;
  common_crop_name: string | null;
}

function trialPayload(data: TrialFormData) {
  return {
    name: data.trialName.trim(),
    description: data.trialDescription?.trim() || undefined,
    trial_type: data.trialType?.trim() || undefined,
    program_id: data.programDbId || undefined,
    start_date: data.startDate || undefined,
    end_date: data.endDate || undefined,
    active: data.active,
    common_crop_name: data.commonCropName?.trim() || undefined,
  };
}

function toTrial(trial: TrialRecord): TrialResponse {
  return {
    trialDbId: trial.id,
    trialName: trial.name,
    trialDescription: trial.description ?? undefined,
    trialType: trial.trial_type ?? undefined,
    programDbId: trial.program_id ?? undefined,
    programName: trial.program_name ?? undefined,
    startDate: trial.start_date ?? undefined,
    endDate: trial.end_date ?? undefined,
    active: trial.active ?? undefined,
    commonCropName: trial.common_crop_name ?? undefined,
  };
}

export class TrialService {
  constructor(private client: ApiClientCore) {}

  /**
   * Create a new trial
   */
  async createTrial(data: TrialFormData): Promise<TrialResponse> {
    const trial = await this.client.post<TrialRecord>('/api/v2/core/trials', trialPayload(data));
    return toTrial(trial);
  }

  async updateTrial(id: string, data: TrialFormData): Promise<TrialResponse> {
    const trial = await this.client.patch<TrialRecord>(
      `/api/v2/core/trials/${encodeURIComponent(id)}`,
      trialPayload(data),
    );
    return toTrial(trial);
  }

  /**
   * Get trial by ID
   */
  async getTrial(trialDbId: string): Promise<TrialResponse> {
    const response = await this.client.get<BrAPIResponse<TrialResponse>>(`/brapi/v2/trials/${trialDbId}`);
    return response.result;
  }

  /**
   * Get list of trials
   */
  async getTrials(page = 0, pageSize = 20, signal?: AbortSignal): Promise<BrAPIListResponse<TrialResponse>> {
    return this.client.get<BrAPIListResponse<TrialResponse>>(`/brapi/v2/trials?page=${page}&pageSize=${pageSize}`, signal ? { signal } : undefined);
  }
}

// Capability-owned service instance on the platform-owned canonical
// transport (credentials mirror the auth store lifecycle). Existing
// consumers (`trialService.*`) are unchanged.
export const trialService = new TrialService(platformTransport);
