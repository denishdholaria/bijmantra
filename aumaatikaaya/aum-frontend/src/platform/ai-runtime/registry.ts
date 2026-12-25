/** UI registry for agent surfaces that are currently reachable in BijMantra. */

import type { AgentDefinition, AgentRegistry } from './types';
import {
  LEGACY_REEVU_LOGO_ICON,
  LEGACY_REEVU_ORCHESTRATOR_ID,
} from '@/platform/ai-runtime/legacyReevu';

/**
 * The compatibility ID is retained for persisted client state. Backend capability
 * access and runtime provider configuration remain authoritative.
 */
const REEVU_AGENT: AgentDefinition = {
  id: LEGACY_REEVU_ORCHESTRATOR_ID,
  name: 'REEVU',
  shortName: 'RVU',
  description: 'Cross-domain agricultural intelligence. Queries breeding data, analyzes trials, and provides research recommendations.',
  icon: LEGACY_REEVU_LOGO_ICON,
  color: 'emerald',
  capabilities: ['chat', 'query', 'analyze', 'recommend', 'cross-domain'],
  isOrchestrator: true,
  requiresConfig: true,
  domains: ['breeding', 'genetics', 'phenotyping', 'germplasm', 'trials'],
};

export const AGENT_REGISTRY: AgentRegistry = {
  agents: [REEVU_AGENT],
  orchestratorId: LEGACY_REEVU_ORCHESTRATOR_ID,
  version: '1.0.0',
};

/**
 * Get agent by ID
 */
export function getAgent(id: string): AgentDefinition | undefined {
  return AGENT_REGISTRY.agents.find(a => a.id === id);
}

/**
 * Get the orchestrator agent
 */
export function getOrchestrator(): AgentDefinition {
  const orchestrator = AGENT_REGISTRY.agents.find(a => a.isOrchestrator);
  if (!orchestrator) {
    throw new Error('No orchestrator agent defined in registry');
  }
  return orchestrator;
}

/** Get all registered agent surfaces. */
export function getActiveAgents(): AgentDefinition[] {
  return AGENT_REGISTRY.agents;
}

/**
 * Get agents by domain
 */
export function getAgentsByDomain(domain: string): AgentDefinition[] {
  return AGENT_REGISTRY.agents.filter(a => a.domains?.includes(domain));
}
