/**
 * Trial Planning — data layer for planning/scheduling.
 * Ownership: capabilities/plant-breeding/trials (ADR-004 §D, Operator E2 decision: Option A distinct DTO)
 * Backend: backend/app/api/bijmantra/trials/trial_planning.py + trial_planning_service.py
 * Distinct from:
 *  - trials/domain/types.ts TrialDesign (experimental design: designType,nGenotypes...)
 *  - trials/data/types.ts TrialFormData/TrialResponse (trial registration)
 */

import type { ApiClientCore } from '@/lib/api/core/client';

// ── Types ──────────────────────────────────────────────────────────────────

/** Planning/scheduling trial — maps to Trial.trial_name + additional_info container. */
export interface PlannedTrial {
  id: string;
  name: string;
  type?: string;
  season?: string;
  year?: number;
  locations: string[];
  entries: number;
  reps: number;
  design?: string;
  status: string; // planning | approved | active | completed | cancelled
  progress: number;
  startDate?: string;
  endDate?: string;
  programId?: string | null;
  programName?: string | null;
  crop?: string;
  objectives?: string;
  totalPlots: number;
  createdBy?: string;
  approvedBy?: string;
  approvedDate?: string;
  createdAt?: string;
  updatedAt?: string;
  resources?: unknown[];
}

/** Reference type for trial type select. Backend: TrialType enum OYT/PYT/AYT... */
export interface TrialType {
  value: string;
  label: string;
}

/** Planning design select option — distinct from domain TrialDesign (experimental). */
export interface TrialDesignOption {
  value: string;
  label: string;
}

export interface TrialPlanningStats {
  totalTrials: number;
  byStatus: Record<string, number>;
  byType: Record<string, number>;
  totalPlots: number;
  totalEntries: number;
  totalEstimatedCost: number;
  planning: number;
  active: number;
  completed: number;
}

export interface TrialTimelineEntry {
  id: string;
  name: string;
  type?: string;
  status?: string;
  startDate?: string;
  endDate?: string;
  locations: number;
  progress: number;
}

export interface PlannedTrialCreate {
  name: string;
  type: string;
  season: string;
  year?: number;
  locations: string[];
  entries: number;
  reps: number;
  design?: string;
  startDate: string;
  endDate?: string;
  programId?: string;
  programName?: string;
  crop?: string;
  objectives?: string;
  createdBy?: string;
}

export type PlannedTrialUpdate = Partial<PlannedTrialCreate> & { status?: string; progress?: number; startDate?: string; endDate?: string };

// ── Service ────────────────────────────────────────────────────────────────

export class TrialPlanningService {
  constructor(private client: ApiClientCore) {}

  async getTrials(params?: { status?: string; type?: string; season?: string; year?: number; crop?: string; search?: string }): Promise<PlannedTrial[]> {
    const qs = new URLSearchParams();
    if (params?.status) qs.set('status', params.status);
    if (params?.type) qs.set('type', params.type);
    if (params?.season) qs.set('season', params.season);
    if (params?.year) qs.set('year', String(params.year));
    if (params?.crop) qs.set('crop', params.crop);
    if (params?.search) qs.set('search', params.search);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return this.client.get<PlannedTrial[]>(`/api/v2/trial-planning${suffix}`);
  }

  async getStatistics(): Promise<TrialPlanningStats> {
    return this.client.get<TrialPlanningStats>('/api/v2/trial-planning/statistics');
  }

  async getTimeline(year?: number): Promise<TrialTimelineEntry[]> {
    const qs = year ? `?year=${year}` : '';
    return this.client.get<TrialTimelineEntry[]>(`/api/v2/trial-planning/timeline${qs}`);
  }

  async getTypes(): Promise<TrialType[]> {
    return this.client.get<TrialType[]>('/api/v2/trial-planning/types');
  }

  async getSeasons(): Promise<string[]> {
    return this.client.get<string[]>('/api/v2/trial-planning/seasons');
  }

  async getDesigns(): Promise<TrialDesignOption[]> {
    return this.client.get<TrialDesignOption[]>('/api/v2/trial-planning/designs');
  }

  async createTrial(data: PlannedTrialCreate): Promise<PlannedTrial> {
    return this.client.post<PlannedTrial>('/api/v2/trial-planning', data);
  }

  async getTrial(trialId: string): Promise<PlannedTrial> {
    return this.client.get<PlannedTrial>(`/api/v2/trial-planning/${trialId}`);
  }

  async updateTrial(trialId: string, data: PlannedTrialUpdate): Promise<PlannedTrial> {
    return this.client.put<PlannedTrial>(`/api/v2/trial-planning/${trialId}`, data);
  }

  async deleteTrial(trialId: string): Promise<{ message: string }> {
    return this.client.delete<{ message: string }>(`/api/v2/trial-planning/${trialId}`);
  }

  async approveTrial(trialId: string, approvedBy: string): Promise<PlannedTrial> {
    const qs = new URLSearchParams({ approved_by: approvedBy });
    return this.client.post<PlannedTrial>(`/api/v2/trial-planning/${trialId}/approve?${qs.toString()}`);
  }

  async startTrial(trialId: string): Promise<PlannedTrial> {
    return this.client.post<PlannedTrial>(`/api/v2/trial-planning/${trialId}/start`);
  }

  async completeTrial(trialId: string): Promise<PlannedTrial> {
    return this.client.post<PlannedTrial>(`/api/v2/trial-planning/${trialId}/complete`);
  }

  async cancelTrial(trialId: string, reason: string): Promise<PlannedTrial> {
    const qs = new URLSearchParams({ reason });
    return this.client.post<PlannedTrial>(`/api/v2/trial-planning/${trialId}/cancel?${qs.toString()}`);
  }

  async getResources(trialId: string): Promise<unknown[]> {
    return this.client.get<unknown[]>(`/api/v2/trial-planning/${trialId}/resources`);
  }

  async addResource(trialId: string, data: { resourceType: string; resourceName: string; quantity: number; unit: string; estimatedCost?: number; status?: string }): Promise<unknown> {
    return this.client.post<unknown>(`/api/v2/trial-planning/${trialId}/resources`, data);
  }
}
