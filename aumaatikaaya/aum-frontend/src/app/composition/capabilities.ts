/**
 * App composition — capability assembly.
 *
 * Ownership: app/composition
 * Responsibility (§7, §9): which capabilities are enabled, how they are
 * composed, how the application runs. Must remain shallow and not manage
 * capability internals. No god registry.
 */

import { getEnabledCapabilityIds } from '@/config/capabilities';
import { germplasmManifest } from '@/capabilities/plant-breeding/germplasm/manifest';
import { germplasmRoutes } from '@/capabilities/plant-breeding/germplasm/routes';
import { breedingManifest } from '@/capabilities/plant-breeding/breeding-workflows/manifest';
import { breedingRoutes } from '@/capabilities/plant-breeding/breeding-workflows/routes';
import { trialsManifest } from '@/capabilities/plant-breeding/trials/manifest';
import { trialsRoutes } from '@/capabilities/plant-breeding/trials/routes';
import { phenotypingManifest } from '@/capabilities/plant-breeding/phenotyping/manifest';
import { phenotypingRoutes } from '@/capabilities/plant-breeding/phenotyping/routes';
import { genomicsManifest } from '@/capabilities/plant-breeding/genomic-analysis/manifest';
import { genomicsRoutes } from '@/capabilities/plant-breeding/genomic-analysis/routes';
import { genotypingManifest } from '@/capabilities/plant-breeding/genotyping/manifest';
import { genotypingRoutes } from '@/capabilities/plant-breeding/genotyping/routes';
import { fieldManifest } from '@/capabilities/field-research/field/manifest';
import { fieldRoutes } from '@/capabilities/field-research/field/routes';
import { soilManifest } from '@/capabilities/field-research/soil/manifest';
import { waterIrrigationManifest } from '@/capabilities/field-research/water-irrigation/manifest';
import { waterIrrigationRoutes } from '@/capabilities/field-research/water-irrigation/routes';
import { soilRoutes } from '@/capabilities/field-research/soil/routes';
import { cropProtectionManifest } from '@/capabilities/field-research/crop-protection/manifest';
import { cropProtectionRoutes } from '@/capabilities/field-research/crop-protection/routes/ownedRoutes';
import { cropIntelligenceManifest } from '@/capabilities/field-research/crop-intelligence/manifest';
import { sunEarthSystemsManifest } from '@/capabilities/field-research/sun-earth-systems/manifest';
import { cropIntelligenceRoutes } from '@/capabilities/field-research/crop-intelligence/routes/ownedRoutes';
import { sensorNetworksManifest } from '@/capabilities/field-research/sensor-networks/manifest';
import { sensorNetworksRoutes } from '@/capabilities/field-research/sensor-networks/routes/ownedRoutes';
import { sunEarthSystemsRoutes } from '@/capabilities/field-research/sun-earth-systems/routes';
import { simulationManifest } from '@/capabilities/simulation/manifest';
import { simulationRoutes } from '@/capabilities/simulation/routes';
import { knowledgeManifest } from '@/capabilities/knowledge/manifest';
import { knowledgeRoutes } from '@/capabilities/knowledge/routes';
import { aiManifest } from '@/capabilities/ai/manifest';
import { aiRoutes } from '@/capabilities/ai/routes';
import { administrationManifest } from '@/capabilities/administration/manifest';
import { administrationRoutes } from '@/capabilities/administration/routes';
import { plantBreedingManifest } from '@/capabilities/plant-breeding/manifest';
import { fieldResearchManifest } from '@/capabilities/field-research/manifest';
import { seedBankManifest } from '@/capabilities/seed-bank/manifest';
import { seedOperationsManifest } from '@/capabilities/seed-operations/manifest';
import { commercialManifest } from '@/capabilities/commercial/manifest';
import { seedBankRoutes } from '@/capabilities/seed-bank/routes';
import { seedOperationsRoutes } from '@/capabilities/seed-operations/routes';
import { commercialRoutes } from '@/capabilities/commercial/routes';
import { seasonalIntelligenceManifest } from '@/capabilities/seasonal-intelligence/manifest';
import { seasonalIntelligenceRoutes } from '@/capabilities/seasonal-intelligence/routes';
import type { RouteObject } from 'react-router-dom';

export interface CapabilityContribution {
  id: string;
  manifest:
    | typeof germplasmManifest
    | typeof breedingManifest
    | typeof trialsManifest
    | typeof phenotypingManifest
    | typeof genomicsManifest
    | typeof genotypingManifest
    | typeof fieldManifest
    | typeof soilManifest
    | typeof cropProtectionManifest
    | typeof cropIntelligenceManifest
    | typeof sensorNetworksManifest
    | typeof simulationManifest
    | typeof knowledgeManifest
    | typeof aiManifest
    | typeof administrationManifest
    | typeof plantBreedingManifest
    | typeof fieldResearchManifest
    | typeof seedBankManifest
    | typeof seedOperationsManifest
    | typeof commercialManifest
    | typeof seasonalIntelligenceManifest;
  routes: RouteObject[];
}

export function getEnabledCapabilities(): CapabilityContribution[] {
  const enabled = getEnabledCapabilityIds();
  const contributions: CapabilityContribution[] = [];

  if (enabled.has(germplasmManifest.id)) {
    contributions.push({
      id: germplasmManifest.id,
      manifest: germplasmManifest,
      routes: germplasmRoutes,
    });
  }

  if (enabled.has(breedingManifest.id)) {
    contributions.push({
      id: breedingManifest.id,
      manifest: breedingManifest,
      routes: breedingRoutes,
    });
  }

  if (enabled.has(trialsManifest.id)) {
    contributions.push({
      id: trialsManifest.id,
      manifest: trialsManifest,
      routes: trialsRoutes,
    });
  }

  if (enabled.has(phenotypingManifest.id)) {
    contributions.push({
      id: phenotypingManifest.id,
      manifest: phenotypingManifest,
      routes: phenotypingRoutes,
    });
  }

  if (enabled.has(genomicsManifest.id)) {
    contributions.push({
      id: genomicsManifest.id,
      manifest: genomicsManifest,
      routes: genomicsRoutes,
    });
  }

  if (enabled.has(genotypingManifest.id)) {
    contributions.push({
      id: genotypingManifest.id,
      manifest: genotypingManifest,
      routes: genotypingRoutes,
    });
  }

  if (enabled.has(fieldManifest.id)) {
    contributions.push({
      id: fieldManifest.id,
      manifest: fieldManifest,
      routes: fieldRoutes,
    });
  }

  if (enabled.has(soilManifest.id)) {
    contributions.push({
      id: soilManifest.id,
      manifest: soilManifest,
      routes: soilRoutes,
    });
  }

  if (enabled.has(waterIrrigationManifest.id)) {
    contributions.push({
      id: waterIrrigationManifest.id,
      manifest: waterIrrigationManifest,
      routes: waterIrrigationRoutes,
    });
  }

  if (enabled.has(cropProtectionManifest.id)) {
    contributions.push({
      id: cropProtectionManifest.id,
      manifest: cropProtectionManifest,
      routes: cropProtectionRoutes,
    });
  }

  if (enabled.has(cropIntelligenceManifest.id)) {
    contributions.push({
      id: cropIntelligenceManifest.id,
      manifest: cropIntelligenceManifest,
      routes: cropIntelligenceRoutes,
    });
  }

  if (enabled.has(sunEarthSystemsManifest.id)) {
    contributions.push({
      id: sunEarthSystemsManifest.id,
      manifest: sunEarthSystemsManifest,
      routes: sunEarthSystemsRoutes,
    });
  }

  if (enabled.has(sensorNetworksManifest.id)) {
    contributions.push({
      id: sensorNetworksManifest.id,
      manifest: sensorNetworksManifest,
      routes: sensorNetworksRoutes,
    });
  }

  if (enabled.has(simulationManifest.id)) {
    contributions.push({
      id: simulationManifest.id,
      manifest: simulationManifest,
      routes: simulationRoutes,
    });
  }

  if (enabled.has(knowledgeManifest.id)) {
    contributions.push({
      id: knowledgeManifest.id,
      manifest: knowledgeManifest,
      routes: knowledgeRoutes,
    });
  }

  if (enabled.has(aiManifest.id)) {
    contributions.push({
      id: aiManifest.id,
      manifest: aiManifest,
      routes: aiRoutes,
    });
  }

  if (enabled.has(administrationManifest.id)) {
    contributions.push({
      id: administrationManifest.id,
      manifest: administrationManifest,
      routes: administrationRoutes,
    });
  }

  if (enabled.has(plantBreedingManifest.id)) {
    contributions.push({
      id: plantBreedingManifest.id,
      manifest: plantBreedingManifest,
      routes: [],
    });
  }

  if (enabled.has(fieldResearchManifest.id)) {
    contributions.push({
      id: fieldResearchManifest.id,
      manifest: fieldResearchManifest,
      routes: [],
    });
  }

  if (enabled.has(seedBankManifest.id)) {
    contributions.push({
      id: seedBankManifest.id,
      manifest: seedBankManifest,
      routes: seedBankRoutes,
    });
  }

  if (enabled.has(seedOperationsManifest.id)) {
    contributions.push({
      id: seedOperationsManifest.id,
      manifest: seedOperationsManifest,
      routes: seedOperationsRoutes,
    });
  }

  if (enabled.has(commercialManifest.id)) {
    contributions.push({
      id: commercialManifest.id,
      manifest: commercialManifest,
      routes: commercialRoutes,
    });
  }

  if (enabled.has(seasonalIntelligenceManifest.id)) {
    contributions.push({
      id: seasonalIntelligenceManifest.id,
      manifest: seasonalIntelligenceManifest,
      routes: seasonalIntelligenceRoutes,
    });
  }

  // Additional capabilities will push their contributions here as they
  // migrate to the capability pack model. Keep this assembly explicit
  // and bounded — do not auto-discover or reflect over internals.

  return contributions;
}

export function getEnabledCapabilityRoutes(): RouteObject[] {
  return getEnabledCapabilities().flatMap((c) => c.routes);
}

export function getEnabledNavigation() {
  return getEnabledCapabilities().map((c) => c.manifest.navigation);
}
