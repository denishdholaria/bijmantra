/**
 * Platform Workspace — Division Definitions — HYBRID ENRICHED
 * Ownership: platform/workspace
 * 
 * Fixes STRATA 2nd/3rd layer collapse (screenshots: Breeding/Trials/Phenotyping
 * showed 1 card instead of 8-12). Root cause: the shallow derive
 * `allCapabilityManifests.map(m=>{sections:[{id:m.id}]})` dropped the
 * 726-line rich hierarchy (`framework/registry/divisions.ts` 13 divisions,
 * 32 sections with `items`).
 * 
 * Strategy: keep capability packs as top-level Apps (18 divisions, matches
 * current screenshot: Breeding, Trials, Phenotyping…), but restore depth by
 * enriching each division with proper `sections` + `items` derived from the
 * pre-refactor registry + current `manifest.routes`.
 * Capability code ownership stays in `capabilities/*`; this file owns navigation.
 * Future: migrate each `sections` block into its owning `manifest.sections`
 * and re-derive, validated by `divisionNavigationProjection.test.ts`.
 */

import type { Division, DivisionSection } from './types';
import { allCapabilityManifests } from '@/config/capabilities';
import { futureDivisions } from './futureDivisions';

// Pre-enriched sections per capability — sourced from
// frontend-preRefactoring/src/framework/registry/divisions.ts
const enrichedById: Record<string, DivisionSection[]> = {
  // Plant breeding pack — split across 6 capability divisions
  breeding: [
    {
      id: 'breeding',
      name: 'Breeding',
      route: '/programs',
      icon: 'Wheat',
      isAbsolute: true,
      items: [
        { id: 'programs', name: 'Programs', route: '/programs', isAbsolute: true },
        { id: 'trials', name: 'Trials', route: '/trials', isAbsolute: true },
        { id: 'studies', name: 'Studies', route: '/studies', isAbsolute: true },
        { id: 'pipeline', name: 'Pipeline', route: '/pipeline', isAbsolute: true },
        { id: 'locations', name: 'Locations', route: '/locations', isAbsolute: true },
        { id: 'seasons', name: 'Seasons', route: '/seasons', isAbsolute: true },
      ],
    },
    {
      id: 'crossing',
      name: 'Crossing',
      route: '/crosses',
      icon: 'GitMerge',
      isAbsolute: true,
      items: [
        { id: 'crosses', name: 'Crosses', route: '/crosses', isAbsolute: true },
        { id: 'crossing-projects', name: 'Crossing Projects', route: '/crossingprojects', isAbsolute: true },
        { id: 'planned-crosses', name: 'Planned Crosses', route: '/plannedcrosses', isAbsolute: true },
        { id: 'cross-planning', name: 'Cross Planning', route: '/crossingplanner', isAbsolute: true },
        { id: 'progeny', name: 'Progeny', route: '/progeny', isAbsolute: true },
        { id: 'pedigree', name: 'Pedigree', route: '/pedigree', isAbsolute: true },
        { id: 'pedigree-3d', name: '3D Pedigree', route: '/pedigree-3d', isAbsolute: true },
      ],
    },
    {
      id: 'selection',
      name: 'Selection',
      route: '/selectionindex',
      icon: 'Target',
      isAbsolute: true,
      items: [
        { id: 'selection-index', name: 'Selection Index', route: '/selectionindex', isAbsolute: true },
        { id: 'selection-index-calculator', name: 'Index Calculator', route: '/selection-index-calculator', isAbsolute: true },
        { id: 'selection-decision', name: 'Selection Decision', route: '/selection-decision', isAbsolute: true },
        { id: 'parent-selection', name: 'Parent Selection', route: '/parent-selection', isAbsolute: true },
        { id: 'cross-prediction', name: 'Cross Prediction', route: '/cross-prediction', isAbsolute: true },
        { id: 'performance-ranking', name: 'Rankings', route: '/performance-ranking', isAbsolute: true },
        { id: 'genetic-gain', name: 'Genetic Gain', route: '/geneticgain', isAbsolute: true },
        { id: 'genetic-gain-tracker', name: 'Gain Tracker', route: '/genetic-gain-tracker', isAbsolute: true },
        { id: 'genetic-gain-calculator', name: 'Gain Calculator', route: '/genetic-gain-calculator', isAbsolute: true },
      ],
    },
  ],
  germplasm: [
    {
      id: 'germplasm-core',
      name: 'Germplasm',
      route: '/germplasm',
      icon: 'Sprout',
      isAbsolute: true,
      items: [
        { id: 'germplasm', name: 'Germplasm', route: '/germplasm', isAbsolute: true },
        { id: 'germplasm-new', name: 'New Accession', route: '/germplasm/new', isAbsolute: true },
        { id: 'germplasm-comparison', name: 'Compare', route: '/germplasm-comparison', isAbsolute: true },
        { id: 'germplasm-passport', name: 'Passport', route: '/germplasm-passport', isAbsolute: true },
        { id: 'germplasm-search', name: 'Search', route: '/germplasm-search', isAbsolute: true },
        { id: 'germplasm-collection', name: 'Collection', route: '/germplasm-collection', isAbsolute: true },
      ],
    },
  ],
  trials: [
    {
      id: 'trials',
      name: 'Trials',
      route: '/trials',
      icon: 'Beaker',
      isAbsolute: true,
      items: [
        { id: 'trial-design', name: 'Trial Design', route: '/trialdesign', isAbsolute: true },
        { id: 'trial-network', name: 'Trial Network', route: '/trial-network', isAbsolute: true },
        { id: 'trial-planning', name: 'Trial Planning', route: '/trialplanning', isAbsolute: true },
        { id: 'trial-summary', name: 'Trial Summary', route: '/trial-summary', isAbsolute: true },
        // C5: /trial-comparison hidden from the live surface (static mock-data shell, no backend wiring; route preserved).
        { id: 'experiment-designer', name: 'Experiment Designer', route: '/experiment-designer', isAbsolute: true },
        { id: 'stability-analysis', name: 'Stability Analysis', route: '/stability-analysis', isAbsolute: true },
      ],
    },
  ],
  phenotyping: [
    {
      id: 'phenotyping',
      name: 'Phenotyping',
      route: '/traits',
      icon: 'Microscope',
      isAbsolute: true,
      items: [
        { id: 'traits', name: 'Traits', route: '/traits', isAbsolute: true },
        { id: 'scales', name: 'Scales', route: '/scales', isAbsolute: true },
        { id: 'observations', name: 'Observations', route: '/observations', isAbsolute: true },
        { id: 'collect-data', name: 'Collect Data', route: '/observations/collect', isAbsolute: true },
        { id: 'observation-units', name: 'Observation Units', route: '/observationunits', isAbsolute: true },
        { id: 'events', name: 'Events', route: '/events', isAbsolute: true },
        { id: 'images', name: 'Images', route: '/images', isAbsolute: true },
        { id: 'ontologies', name: 'Ontologies', route: '/ontologies', isAbsolute: true },
        { id: 'data-quality', name: 'Data Quality', route: '/dataquality', isAbsolute: true },
        { id: 'comparison', name: 'Comparison', route: '/comparison', isAbsolute: true },
        { id: 'phenotype-analysis', name: 'Phenotype Analysis', route: '/phenotype-analysis', isAbsolute: true },
        { id: 'phenomic-selection', name: 'Phenomic Selection', route: '/phenomic-selection', isAbsolute: true },
        { id: 'phenomic-upload', name: 'Phenomic Upload', route: '/phenomic-upload', isAbsolute: true },
      ],
    },
  ],
  genotyping: [
    {
      id: 'genotyping',
      name: 'Genotyping',
      route: '/samples',
      icon: 'TestTube2',
      isAbsolute: true,
      items: [
        { id: 'samples', name: 'Samples', route: '/samples', isAbsolute: true },
        { id: 'samples-new', name: 'New Sample', route: '/samples/new', isAbsolute: true },
        { id: 'variants', name: 'Variants', route: '/variants', isAbsolute: true },
        { id: 'allele-matrix', name: 'Allele Matrix', route: '/allelematrix', isAbsolute: true },
        { id: 'plates', name: 'Plates', route: '/plates', isAbsolute: true },
        { id: 'genome-maps', name: 'Genome Maps', route: '/genomemaps', isAbsolute: true },
        { id: 'references', name: 'References', route: '/references', isAbsolute: true },
        { id: 'calls', name: 'Calls', route: '/calls', isAbsolute: true },
      ],
    },
  ],
  genomics: [
    {
      id: 'genomics',
      name: 'Genomics',
      route: '/genetic-diversity',
      icon: 'Dna',
      isAbsolute: true,
      items: [
        { id: 'genetic-diversity', name: 'Genetic Diversity', route: '/genetic-diversity', isAbsolute: true },
        { id: 'population-genetics', name: 'Population Genetics', route: '/population-genetics', isAbsolute: true },
        { id: 'linkage-disequilibrium', name: 'LD Analysis', route: '/linkage-disequilibrium', isAbsolute: true },
        { id: 'haplotype-analysis', name: 'Haplotypes', route: '/haplotype-analysis', isAbsolute: true },
        { id: 'parentage-analysis', name: 'Parentage', route: '/parentage-analysis', isAbsolute: true },
        { id: 'molecular-breeding', name: 'Molecular Breeding', route: '/molecular-breeding', isAbsolute: true },
      ],
    },
    {
      id: 'breeding-methods',
      name: 'Breeding Methods',
      route: '/breeding-values',
      icon: 'FlaskConical',
      isAbsolute: true,
      items: [
        { id: 'breeding-values', name: 'Breeding Values', route: '/breeding-values', isAbsolute: true },
        { id: 'breeding-value-calculator', name: 'BLUP Calculator', route: '/breeding-value-calculator', isAbsolute: true },
        { id: 'genomic-selection', name: 'Genomic Selection', route: '/genomic-selection', isAbsolute: true },
        { id: 'speed-breeding', name: 'Speed Breeding', route: '/speed-breeding', isAbsolute: true },
        { id: 'doubled-haploid', name: 'Doubled Haploid', route: '/doubled-haploid', isAbsolute: true },
      ],
    },
    {
      id: 'multi-env',
      name: 'Multi-Env Analysis',
      route: '/genetic-correlation',
      icon: 'Globe',
      isAbsolute: true,
      items: [
        // C5: /genetic-correlation hidden from the live surface (static mock-data shell, no backend wiring; route preserved).
        { id: 'qtl-mapping', name: 'QTL Mapping', route: '/qtl-mapping', isAbsolute: true },
        { id: 'mas', name: 'Marker-Assisted Selection', route: '/marker-assisted-selection', isAbsolute: true },
        { id: 'gxe', name: 'G×E Interaction', route: '/gxe-interaction', isAbsolute: true },
      ],
    },
  ],
  field: [
    {
      id: 'field',
      name: 'Field',
      route: '/field-map',
      icon: 'Map',
      isAbsolute: true,
      items: [
        { id: 'field-book', name: 'Field Book', route: '/fieldbook', isAbsolute: true },
        { id: 'field-map', name: 'Field Map', route: '/field-map', isAbsolute: true },
        { id: 'field-layout', name: 'Field Layout', route: '/fieldlayout', isAbsolute: true },
        { id: 'field-planning', name: 'Field Planning', route: '/field-planning', isAbsolute: true },
        { id: 'field-scanner', name: 'Field Scanner', route: '/field-scanner', isAbsolute: true },
        { id: 'plot-history', name: 'Plot History', route: '/plot-history', isAbsolute: true },
        { id: 'yield-map', name: 'Yield Map', route: '/yieldmap', isAbsolute: true },
        { id: 'harvest-log', name: 'Harvest Log', route: '/harvest-log', isAbsolute: true },
        { id: 'nursery-management', name: 'Nursery', route: '/nursery', isAbsolute: true },
        { id: 'labels', name: 'Labels', route: '/labels', isAbsolute: true },
      ],
    },
  ],
  soil: [
    {
      id: 'soil',
      name: 'Soil',
      route: '/soil-analysis',
      icon: 'Mountain',
      isAbsolute: true,
      items: [
        { id: 'soil-analysis', name: 'Soil Analysis', route: '/soil-analysis', isAbsolute: true },
        { id: 'nutrient-dashboard', name: 'Nutrient Dashboard', route: '/soil-nutrients', isAbsolute: true },
        { id: 'carbon-tracker', name: 'Carbon Tracker', route: '/soil-nutrients/carbon', isAbsolute: true },
        { id: 'prescriptions', name: 'Prescriptions', route: '/soil-nutrients/prescriptions', isAbsolute: true },
        { id: 'soil-health', name: 'Soil Health', route: '/soil-nutrients/soil-health', isAbsolute: true },
        { id: 'soil-tests', name: 'Soil Tests', route: '/soil-nutrients/soil-tests', isAbsolute: true },
      ],
    },
  ],
  'water-irrigation': [
    {
      id: 'water-irrigation',
      name: 'Water & Irrigation',
      route: '/water-irrigation',
      icon: 'Droplets',
      isAbsolute: true,
      items: [
        { id: 'dashboard', name: 'Dashboard', route: '/water-irrigation', isAbsolute: true },
        { id: 'soil-moisture', name: 'Soil Moisture', route: '/water-irrigation/moisture', isAbsolute: true },
        { id: 'water-balance', name: 'Water Balance', route: '/water-irrigation/balance', isAbsolute: true },
        { id: 'irrigation-schedules', name: 'Irrigation Schedules', route: '/water-irrigation/schedules', isAbsolute: true },
      ],
    },
  ],
  'crop-protection': [
    {
      id: 'crop-protection',
      name: 'Crop Protection',
      route: '/pest-monitor',
      icon: 'Shield',
      isAbsolute: true,
      items: [
        // C5: /pest-monitor hidden from the live surface (static mock-data shell, no backend wiring; route preserved).
        { id: 'disease-atlas', name: 'Disease Atlas', route: '/disease-atlas', isAbsolute: true },
        { id: 'disease-resistance', name: 'Disease Resistance', route: '/disease-resistance', isAbsolute: true },
        { id: 'abiotic-stress', name: 'Abiotic Stress', route: '/abiotic-stress', isAbsolute: true },
        { id: 'pest-observations', name: 'Pest Observations', route: '/crop-protection/pest-observations', isAbsolute: true },
        { id: 'disease-risk', name: 'Disease Risk', route: '/crop-protection/disease-risk-forecast', isAbsolute: true },
      ],
    },
  ],
  'crop-intelligence': [
    {
      id: 'crop-intelligence',
      name: 'Crop Intelligence',
      route: '/crop-health',
      icon: 'Wheat',
      isAbsolute: true,
      items: [
        { id: 'crop-health', name: 'Crop Health', route: '/crop-health', isAbsolute: true },
        { id: 'yield-predictor', name: 'Yield Predictor', route: '/yield-predictor', isAbsolute: true },
        { id: 'fertilizer', name: 'Fertilizer Calculator', route: '/fertilizer', isAbsolute: true },
        { id: 'gdd-tracker', name: 'GDD Tracker', route: '/crop-intelligence/gdd-tracker', isAbsolute: true },
        { id: 'crop-suitability', name: 'Crop Suitability', route: '/crop-intelligence/crop-suitability', isAbsolute: true },
      ],
    },
  ],
  'sensor-networks': [
    {
      id: 'sensor-networks',
      name: 'Sensor Networks',
      route: '/sensor-networks',
      icon: 'Radio',
      isAbsolute: true,
      items: [
        { id: 'dashboard', name: 'Dashboard', route: '/sensor-networks', isAbsolute: true },
        { id: 'devices', name: 'Devices', route: '/sensor-networks/devices', isAbsolute: true },
        { id: 'live', name: 'Live Data', route: '/sensor-networks/live', isAbsolute: true },
        { id: 'aggregates', name: 'Aggregates', route: '/sensor-networks/aggregates', isAbsolute: true },
        { id: 'alerts', name: 'Alerts', route: '/sensor-networks/alerts', isAbsolute: true },
      ],
    },
  ],
  'seed-bank': [
    {
      id: 'overview',
      name: 'Overview',
      route: '/seed-bank',
      icon: 'LayoutDashboard',
      isAbsolute: true,
      items: [
        { id: 'dashboard', name: 'Dashboard', route: '/seed-bank', isAbsolute: true },
        { id: 'vault', name: 'Vault Management', route: '/seed-bank/vault', isAbsolute: true },
        { id: 'monitoring', name: 'Vault Monitoring', route: '/seed-bank/monitoring', isAbsolute: true },
        { id: 'offline', name: 'Offline Data Entry', route: '/seed-bank/offline', isAbsolute: true },
      ],
    },
    {
      id: 'accessions',
      name: 'Accession Search',
      route: '/seed-bank/accessions',
      icon: 'Sprout',
      isAbsolute: true,
      items: [
        { id: 'all', name: 'Accession Search', route: '/seed-bank/accessions', isAbsolute: true },
        { id: 'register', name: 'Register New', route: '/seed-bank/accessions/new', isAbsolute: true },
        { id: 'seed-lots', name: 'Research Seed Lots', route: '/seed-bank/lots', isAbsolute: true },
      ],
    },
    {
      id: 'conservation',
      name: 'Conservation',
      route: '/seed-bank/conservation',
      icon: 'Shield',
      isAbsolute: true,
      items: [
        { id: 'status', name: 'Conservation Status', route: '/seed-bank/conservation', isAbsolute: true },
        { id: 'viability', name: 'Viability Testing', route: '/seed-bank/viability', isAbsolute: true },
        { id: 'regeneration', name: 'Regeneration Planning', route: '/seed-bank/regeneration', isAbsolute: true },
      ],
    },
    {
      id: 'exchange',
      name: 'Exchange',
      route: '/seed-bank/exchange',
      icon: 'ArrowLeftRight',
      isAbsolute: true,
      items: [
        { id: 'germplasm-exchange', name: 'Germplasm Exchange', route: '/seed-bank/exchange', isAbsolute: true },
        { id: 'mcpd', name: 'MCPD Exchange', route: '/seed-bank/mcpd', isAbsolute: true },
        { id: 'mta', name: 'MTA Management', route: '/seed-bank/mta', isAbsolute: true },
      ],
    },
  ],
  'seed-operations': [
    {
      id: 'overview',
      name: 'Operations Overview',
      route: '/seed-operations/dashboard',
      icon: 'BarChart3',
      isAbsolute: true,
    },
    {
      id: 'lab-testing',
      name: 'Lab Testing',
      route: '/seed-operations/samples',
      icon: 'FlaskConical',
      isAbsolute: true,
      items: [
        { id: 'samples', name: 'Samples', route: '/seed-operations/samples', isAbsolute: true },
        { id: 'testing', name: 'Tests', route: '/seed-operations/testing', isAbsolute: true },
        { id: 'certificates', name: 'Certificates', route: '/seed-operations/certificates', isAbsolute: true },
      ],
    },
    {
      id: 'inventory',
      name: 'Inventory',
      route: '/seed-operations/warehouse',
      icon: 'Package',
      isAbsolute: true,
      items: [
        { id: 'warehouse', name: 'Warehouse', route: '/seed-operations/warehouse', isAbsolute: true },
        { id: 'alerts', name: 'Alerts', route: '/seed-operations/alerts', isAbsolute: true },
      ],
    },
    {
      id: 'dispatch',
      name: 'Dispatch',
      route: '/seed-operations/dispatch',
      icon: 'Truck',
      isAbsolute: true,
      items: [
        { id: 'create-dispatch', name: 'Create Dispatch', route: '/seed-operations/dispatch', isAbsolute: true },
        { id: 'history', name: 'History', route: '/seed-operations/dispatch-history', isAbsolute: true },
        { id: 'firms', name: 'Firms', route: '/seed-operations/firms', isAbsolute: true },
      ],
    },
  ],
  knowledge: [
    { id: 'help', name: 'Help Center', route: '/help', icon: 'HelpCircle', isAbsolute: true },
    { id: 'knowledge-graph', name: 'Knowledge Graph', route: '/knowledge-graph', icon: 'Network', isAbsolute: true },
    { id: 'research-assets', name: 'Research Assets', route: '/knowledge/research-assets', icon: 'Database', isAbsolute: true },
    { id: 'federated-assets', name: 'Federated Assets', route: '/data/federated-assets', icon: 'Database', isAbsolute: true },
    { id: 'training', name: 'Training Hub', route: '/knowledge/training', icon: 'GraduationCap', isAbsolute: true },
    { id: 'glossary', name: 'Glossary', route: '/glossary', icon: 'Book', isAbsolute: true },
  ],
  // C1 (surface reconciliation): exactly one canonical vision route is exposed
  // (/ai-vision — owns the datasets/training/registry subtree in ai/routes and
  // is the redirect target of the /vision-dashboard alias). /plant-vision renders
  // the same dashboard component (capability route wins over the legacy copy) so
  // it is a duplicate root; /ai-assistant is a registered alias to /reevu, not a
  // page. Both stay routed (deep-linkable) but are out of the live surface.
  // Section route fixed to the canonical /reevu for the same reason.
  ai: [
    {
      id: 'ai',
      name: 'AI',
      route: '/ai-assistant',
      icon: 'MessageSquare',
      isAbsolute: true,
      items: [
        { id: 'reevu', name: 'REEVU', route: '/reevu', isAbsolute: true },
        { id: 'ai-vision', name: 'AI Vision', route: '/ai-vision', isAbsolute: true },
        { id: 'devguru', name: 'DevGuru', route: '/devguru', isAbsolute: true },
        { id: 'insights', name: 'Insights', route: '/insights', isAbsolute: true },
        { id: 'ai-settings', name: 'AI Settings', route: '/ai-settings', isAbsolute: true },
        { id: 'apex-analytics', name: 'Analytics', route: '/apex-analytics', isAbsolute: true },
      ],
    },
  ],
  administration: [
    {
      id: 'general',
      name: 'General',
      route: '/settings',
      icon: 'Settings',
      isAbsolute: true,
      items: [
        { id: 'settings', name: 'Settings', route: '/settings', isAbsolute: true },
        { id: 'profile', name: 'Profile', route: '/profile', isAbsolute: true },
        { id: 'users', name: 'Users', route: '/users', isAbsolute: true },
        { id: 'team-management', name: 'Team', route: '/team-management', isAbsolute: true },
      ],
    },
    {
      id: 'system',
      name: 'System',
      route: '/system-health',
      icon: 'Activity',
      isAbsolute: true,
      items: [
        { id: 'system-health', name: 'System Health', route: '/system-health', isAbsolute: true },
        { id: 'auditlog', name: 'Audit Log', route: '/auditlog', isAbsolute: true },
        { id: 'offline', name: 'Offline Mode', route: '/offline', isAbsolute: true },
      ],
    },
  ],
  'plant-breeding': [
    {
      id: 'germplasm',
      name: 'Germplasm',
      route: '/germplasm',
      icon: 'Sprout',
      isAbsolute: true,
      items: [
        { id: 'germplasm', name: 'Germplasm', route: '/germplasm', isAbsolute: true },
        { id: 'germplasm-comparison', name: 'Compare', route: '/germplasm-comparison', isAbsolute: true },
        { id: 'germplasm-passport', name: 'Passport', route: '/germplasm-passport', isAbsolute: true },
      ],
    },
    {
      id: 'breeding-workflows',
      name: 'Breeding Workflows',
      route: '/programs',
      icon: 'Wheat',
      isAbsolute: true,
      items: [
        { id: 'programs', name: 'Programs', route: '/programs', isAbsolute: true },
        { id: 'trials', name: 'Trials', route: '/trials', isAbsolute: true },
        { id: 'crosses', name: 'Crosses', route: '/crosses', isAbsolute: true },
        { id: 'cross-planning', name: 'Cross Planning', route: '/crossingplanner', isAbsolute: true },
      ],
    },
    {
      id: 'trials-sub',
      name: 'Trials',
      route: '/trials',
      icon: 'Beaker',
      isAbsolute: true,
      items: [
        { id: 'trial-design', name: 'Trial Design', route: '/trialdesign', isAbsolute: true },
        { id: 'trial-network', name: 'Trial Network', route: '/trial-network', isAbsolute: true },
        { id: 'trial-summary', name: 'Trial Summary', route: '/trial-summary', isAbsolute: true },
      ],
    },
    {
      id: 'phenotyping-sub',
      name: 'Phenotyping',
      route: '/traits',
      icon: 'Microscope',
      isAbsolute: true,
      items: [
        { id: 'traits', name: 'Traits', route: '/traits', isAbsolute: true },
        { id: 'observations', name: 'Observations', route: '/observations', isAbsolute: true },
      ],
    },
  ],
  'field-research': [
    {
      id: 'field',
      name: 'Field',
      route: '/field-map',
      icon: 'Map',
      isAbsolute: true,
      items: [
        { id: 'field-map', name: 'Field Map', route: '/field-map', isAbsolute: true },
        { id: 'field-book', name: 'Field Book', route: '/fieldbook', isAbsolute: true },
        { id: 'field-planning', name: 'Field Planning', route: '/field-planning', isAbsolute: true },
      ],
    },
    {
      id: 'soil',
      name: 'Soil',
      route: '/soil-analysis',
      icon: 'Mountain',
      isAbsolute: true,
      items: [
        { id: 'soil-analysis', name: 'Soil Analysis', route: '/soil-analysis', isAbsolute: true },
        { id: 'soil-health', name: 'Soil Health', route: '/soil-nutrients/soil-health', isAbsolute: true },
      ],
    },
    {
      id: 'crop-intel',
      name: 'Crop Intelligence',
      route: '/crop-health',
      icon: 'Wheat',
      isAbsolute: true,
      items: [
        { id: 'crop-health', name: 'Crop Health', route: '/crop-health', isAbsolute: true },
        { id: 'yield-predictor', name: 'Yield Predictor', route: '/yield-predictor', isAbsolute: true },
      ],
    },
  ],
};

// Core builder — keep post top-level Apps (Breeding, Trials…) but restore depth
export const divisions: Division[] = allCapabilityManifests
  .filter(m => m.lifecycle === 'active')
  .map(manifest => {
    const enriched = enrichedById[manifest.id];
    if (enriched) {
      return {
        id: manifest.id,
        name: manifest.title,
        description: manifest.description,
        icon: manifest.navigation.icon,
        route: manifest.navigation.landingRoute,
        requiredPermissions: manifest.requiredPermissions as string[],
        status: 'active' as const,
        version: manifest.version,
        sections: enriched,
      };
    }
    // fallback: single section derived from manifest (preserves capability even if not enriched)
    return {
      id: manifest.id,
      name: manifest.title,
      description: manifest.description,
      icon: manifest.navigation.icon,
      route: manifest.navigation.landingRoute,
      requiredPermissions: manifest.requiredPermissions as string[],
      status: 'active' as const,
      version: manifest.version,
      sections: [
        {
          id: manifest.id,
          name: manifest.navigation.label,
          route: manifest.navigation.landingRoute,
          icon: manifest.navigation.icon,
          isAbsolute: true,
        },
      ],
    };
  });

// Also add legacy aggregate divisions that have no manifest but were expected
// as top folders (Plant Sciences, Tools, Space Research, Settings, Home)
// if they are not already covered by manifests. They are kept for deep
// hierarchy compatibility and to match the 250-page mental model.
const legacyAdditions: Division[] = [
  {
    id: 'plant-sciences',
    name: 'Plant Sciences',
    description: 'Breeding, genomics, phenotyping, and field operations — legacy aggregate',
    icon: 'Seedling',
    route: '/programs',
    requiredPermissions: ['read:plant_sciences'],
    status: 'active',
    version: '1.0.0',
    sections: [
      {
        id: 'breeding',
        name: 'Breeding',
        route: '/programs',
        icon: 'Wheat',
        isAbsolute: true,
        items: [
          { id: 'programs', name: 'Programs', route: '/programs', isAbsolute: true },
          { id: 'trials', name: 'Trials', route: '/trials', isAbsolute: true },
          { id: 'germplasm', name: 'Germplasm', route: '/germplasm', isAbsolute: true },
          { id: 'locations', name: 'Locations', route: '/locations', isAbsolute: true },
        ],
      },
      {
        id: 'phenotyping',
        name: 'Phenotyping',
        route: '/traits',
        icon: 'Microscope',
        isAbsolute: true,
        items: [
          { id: 'traits', name: 'Traits', route: '/traits', isAbsolute: true },
          { id: 'observations', name: 'Observations', route: '/observations', isAbsolute: true },
          { id: 'events', name: 'Events', route: '/events', isAbsolute: true },
        ],
      },
    ],
  },
];

// Keep `divisions` as the hybrid (capability-enriched) for STRATA.
// Also retain legacy aggregates (Plant Sciences) for deep hierarchy
// and 250-page mental model. Deduplicate by id.
for (const d of legacyAdditions) if (!divisions.find(x=>x.id===d.id)) divisions.push(d);

const routeBackedPreviewDivisionIds = new Set(['water-irrigation']);
for (const candidate of futureDivisions) {
  if (!routeBackedPreviewDivisionIds.has(candidate.id) || divisions.some(d => d.id === candidate.id)) continue;
  divisions.push({
    id: candidate.id,
    name: candidate.name,
    description: candidate.description,
    icon: candidate.icon,
    route: candidate.route,
    requiredPermissions: candidate.requiredPermissions,
    status: 'preview',
    version: candidate.version,
    sections: [
      {
        id: 'overview',
        name: 'Overview',
        route: candidate.route,
        isAbsolute: true,
        items: [{ id: 'dashboard', name: 'Dashboard', route: candidate.route, isAbsolute: true }],
      },
      ...(candidate.sections ?? []),
    ],
  });
}

export function getDivision(id: string): Division | undefined {
  return divisions.find(d => d.id === id);
}

export function getDivisionsByStatus(status: Division['status']): Division[] {
  return divisions.filter(d => d.status === status);
}

export const NAVIGATION_AGGREGATE_DIVISION_IDS = [
  'plant-breeding',
  'field-research',
  'plant-sciences',
] as const;
const navigationAggregateDivisionIds = new Set<string>(NAVIGATION_AGGREGATE_DIVISION_IDS);

export function getNavigableDivisions(_enabledFlags?: Set<string>): Division[] {
  const result = divisions.filter(
    division =>
      (division.status === 'active' || division.status === 'preview') &&
      !navigationAggregateDivisionIds.has(division.id),
  );
  // Option C hybrid: flatten small divisions (<=8 pages) to depth 2
  for (const d of result) {
    const pageCount = (d.sections || []).reduce((sum, sec) => sum + (sec.items?.length || 0), 0);
    d.flatten = pageCount <= 8;
  }
  return result;
}
