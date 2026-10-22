/**
 * Trials capability — public boundary (§10)
 */

export { trialsManifest } from './manifest';
export type { TrialDesign, TrialSummary } from './domain/types';

/**
 * Public Trial read/write contract.
 *
 * External consumers must import Trial data operations from this boundary,
 * never from `trials/data/*` internals and never from the legacy
 * `apiClient` service registry. Backed by `ApiClientCore` via the
 * platform-owned authenticated transport.
 */
export { trialService, TrialService } from './data/trialService';
