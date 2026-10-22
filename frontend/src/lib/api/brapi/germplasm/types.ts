/**
 * Shim — canonical types moved to capabilities/germplasm/domain/types
 * Ownership: capabilities/germplasm/domain (§18)
 * This file re-exports for backward compatibility during migration.
 */
export type { Germplasm } from '@/capabilities/plant-breeding/germplasm/domain/types';
export type { Cross } from '@/capabilities/plant-breeding/germplasm/domain/types';
// Cross remains here temporarily until breeding ownership clarified; re-exporting same for now
