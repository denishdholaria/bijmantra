/**
 * AI domain — AI runtime and model invariants.
 * Ownership: capabilities/ai/domain
 */

export interface AIModel {
  id: string;
  name: string;
  provider: string;
  lifecycle: string;
}

export interface ProviderPreset {
  label: string;
  provider_key: string;
  display_name: string;
  base_url: string;
}

export interface ModelPreset {
  label: string;
  model_name: string;
  display_name: string;
  capability_tags: string;
}

export type WorkbenchMessageRole = 'user' | 'assistant' | 'system';

export interface WorkbenchMessage {
  id: string;
  role: WorkbenchMessageRole;
  content: string;
  timestamp: string;
}
