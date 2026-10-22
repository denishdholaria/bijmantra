/**
 * Germplasm domain constants — invariants and lookup tables.
 * Ownership: capabilities/germplasm/domain
 */

export const biologicalStatusMap: Record<string, string> = {
  '100': 'Wild',
  '110': 'Natural',
  '120': 'Semi-natural/Wild',
  '200': 'Weedy',
  '300': 'Traditional cultivar/Landrace',
  '400': 'Breeding/Research Material',
  '410': "Breeder's Line",
  '411': 'Synthetic Population',
  '412': 'Hybrid',
  '413': 'Founder Stock',
  '414': 'Mutant',
  '415': 'Near Isogenic Line',
  '500': 'Advanced/Improved Cultivar',
  '999': 'Other',
};

export const GERMPLASM_PAGE_SIZE = 20;

export const GERMPLASM_STORAGE_CODES = [
  '10',
  '11',
  '12',
  '13',
  '20',
] as const;
