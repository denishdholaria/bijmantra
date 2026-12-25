/**
 * Plant Breeding — composite public boundary.
 * Ownership: capabilities/plant-breeding
 * Re-exports sub-capability public boundaries. Other majors import via this or via sub-pack directly via public API.
 */

// Sub-capability manifests (for app/composition aggregation)
export { plantBreedingManifest } from './manifest';

// Re-export sub-packs via their public boundaries (when nested, import via @/capabilities/plant-breeding/germplasm etc.)
// For now, sub-packs remain at top-level with shims at new location; this barrel will become canonical after move.
// Example after move: export { germplasmManifest } from './germplasm/manifest';

export const plantBreedingSubCapabilities = ['germplasm', 'trials', 'phenotyping', 'genotyping', 'genomic-analysis'] as const;
