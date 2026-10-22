/**
 * Trial Creation Types — UI layer
 * Canonical TrialFormData/TrialResponse now owned by data/types.ts (E5).
 * This file retains UI state and re-exports data DTOs for backward compat.
 */

export type { TrialFormData, TrialResponse } from '../../data/types';

export interface TrialCreationState {
  isLoading: boolean;
  isEmpty: boolean;
  error: string | null;
  success: boolean;
  createdTrialId?: string;
}
