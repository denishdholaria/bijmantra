/**
 * Commercial domain — DUS and licensing invariants.
 * Ownership: capabilities/commercial/domain
 */

export interface License {
  id: string;
  variety_name: string;
  crop: string;
  breeder_id: string;
  organization_id: string;
  status: 'pending' | 'approved' | 'rejected';
  key_traits: string[];
}

export interface DUSTrial {
  trialDbId: string;
  crop_code: string;
  trial_name: string;
  year: number;
  location: string;
  status: string;
  sample_size: number;
}

export interface DUSCrop {
  crop_code: string;
  crop_name: string;
  total_trials: number;
}

export interface DUSCharacter {
  character_id: string;
  name: string;
  type: string;
}
