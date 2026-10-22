/**
 * Trial Creation Module
 * Barrel export for trial creation components and utilities.
 * D-T3: ui/ tree consolidated into ui/pages (canonical). This barrel
 * re-exports from ./pages to preserve the trials/ui import surface
 * (consumed by breeding-workflows TrialForm).
 */

export { TrialCreationForm } from './pages';
export type { TrialFormData, TrialCreationState, TrialResponse } from './pages';
