/**
 * Capability enable/disable configuration — composition boundary.
 *
 * Ownership: config (app composition consumes this)
 *
 * Directive §27: enable/disable is decided at composition, not scattered
 * `if (germplasmEnabled)` throughout the app.
 */

import { germplasmManifest } from '@/capabilities/plant-breeding/germplasm/manifest';
import { breedingManifest } from '@/capabilities/plant-breeding/breeding-workflows/manifest';
import { trialsManifest } from '@/capabilities/plant-breeding/trials/manifest';
import { fieldManifest } from '@/capabilities/field-research/field/manifest';
import { soilManifest } from '@/capabilities/field-research/soil/manifest';
import { waterIrrigationManifest } from '@/capabilities/field-research/water-irrigation/manifest';
import { cropProtectionManifest } from '@/capabilities/field-research/crop-protection/manifest';
import { cropIntelligenceManifest } from '@/capabilities/field-research/crop-intelligence/manifest';
import { sensorNetworksManifest } from '@/capabilities/field-research/sensor-networks/manifest';
import { sunEarthSystemsManifest } from '@/capabilities/field-research/sun-earth-systems/manifest';
import { genomicsManifest } from '@/capabilities/plant-breeding/genomic-analysis/manifest';
import { genotypingManifest } from '@/capabilities/plant-breeding/genotyping/manifest';
import { phenotypingManifest } from '@/capabilities/plant-breeding/phenotyping/manifest';
import { simulationManifest } from '@/capabilities/simulation/manifest';
import { knowledgeManifest } from '@/capabilities/knowledge/manifest';
import { aiManifest } from '@/capabilities/ai/manifest';
import { administrationManifest } from '@/capabilities/administration/manifest';
import { plantBreedingManifest } from '@/capabilities/plant-breeding/manifest';
import { fieldResearchManifest } from '@/capabilities/field-research/manifest';
import { seedBankManifest } from '@/capabilities/seed-bank/manifest';
import { seedOperationsManifest } from '@/capabilities/seed-operations/manifest';
import { commercialManifest } from '@/capabilities/commercial/manifest';
import { seasonalIntelligenceManifest } from '@/capabilities/seasonal-intelligence/manifest';

export const allCapabilityManifests = [
  plantBreedingManifest,
  germplasmManifest,
  breedingManifest,
  trialsManifest,
  phenotypingManifest,
  genomicsManifest,
  genotypingManifest,
  fieldManifest,
  soilManifest,
  waterIrrigationManifest,
  cropProtectionManifest,
  cropIntelligenceManifest,
  sensorNetworksManifest,
  sunEarthSystemsManifest,
  fieldResearchManifest,
  seedBankManifest,
  seedOperationsManifest,
  commercialManifest,
  simulationManifest,
  knowledgeManifest,
  aiManifest,
  administrationManifest,
  seasonalIntelligenceManifest,
] as const;

export type CapabilityId = (typeof allCapabilityManifests)[number]['id'];

function parseEnvEnabled(): Set<string> | null {
  const raw = (import.meta as unknown as { env?: Record<string, string> }).env?.VITE_ENABLED_CAPABILITIES;
  if (!raw || typeof raw !== 'string' || raw.trim() === '') return null;
  return new Set(
    raw
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean),
  );
}

export function getEnabledCapabilityIds(): Set<string> {
  const envSet = parseEnvEnabled();
  if (envSet) return envSet;
  return new Set(allCapabilityManifests.filter((m) => m.enabledByDefault).map((m) => m.id));
}

export function isCapabilityEnabled(id: string): boolean {
  return getEnabledCapabilityIds().has(id);
}
