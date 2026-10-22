/**
 * Germplasm state — capability-scoped client state.
 *
 * Ownership: capabilities/germplasm/state
 *
 * Germplasm currently relies on server state via TanStack Query.
 * This module is reserved for true client state (filters, selections,
 * draft edits) should the capability require it. Kept empty to avoid
 * ceremony until justified (§5, §26).
 */

// Placeholder — no client state yet. Queries live in ui/hooks and data/.
export const germplasmStatePlaceholder = true;
