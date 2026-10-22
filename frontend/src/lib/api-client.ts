/**
 * BrAPI Client — compatibility aggregator.
 *
 * All service imports now resolve directly to capability-owned data modules
 * (`@/capabilities/<cap>/data/*`) and platform/shared modules. Zero `./api/*`
 * barrel imports remain; the horizontal `lib/api` layer is out of this file's
 * import graph.
 *
 * MAJOR MILESTONE: Delete this file when 0 consumers `from '@/lib/api-client'`
 * remain — new code imports services from capability data modules directly.
 */
/**
 * BrAPI Client
 * HTTP client for communicating with the backend API
 *
 * ## Error Handling (preview-1)
 * Uses ApiError from api-errors.ts for typed error handling.
 * - ApiError.type: Enum of error types (UNAUTHORIZED, NOT_FOUND, etc.)
 * - ApiError.getUserMessage(): User-friendly error message
 * - ApiError.isAuthError(): Check if auth-related
 * - ApiError.isRetryable: Whether request can be retried
 *
 * ## Logging
 * Uses logger from logger.ts for centralized logging.
 * Set VITE_LOG_LEVEL in .env to control verbosity (DEBUG, INFO, WARN, ERROR)
 *
 * ## Query Building
 * Current methods use URLSearchParams directly for simplicity.
 * For complex filtering needs, see api-helpers.ts QueryBuilder (v1.1 adoption).
 */

import { ApiClientCore } from "@/lib/api/core/client";
import { AuthService } from "@/lib/api/core/auth";
import { GlobalSearchService } from "@/platform/search/global-search";
import { KnowledgeGraphService, ResearchAssetService } from "@/capabilities/knowledge/data";
import { LicensingService } from "@/capabilities/commercial/data/licensing";
import {
  LocationService,
  ProgramService,
} from "@/capabilities/plant-breeding/breeding-workflows/data";
import {
  ListService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/lists";
import {
  PeopleService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/people";
import {
  SeasonService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/seasons";
import {
  GermplasmService,
} from "@/capabilities/plant-breeding/germplasm/data";
import { SeedLotService } from "@/capabilities/plant-breeding/germplasm/data/seed-lots";
import {
  CrossService,
} from "@/capabilities/plant-breeding/breeding-workflows/data";
import { FieldScannerService } from "@/capabilities/field-research/field/data";
import { AuditLogService } from "@/capabilities/administration/data/audit-log";
import { ReferencesService } from "@/capabilities/plant-breeding/genotyping/data/references";
import {
  ObservationService,
  EventsService,
  ScalesService,
  ImagesService,
  OntologiesService,
} from "@/capabilities/plant-breeding/phenotyping/data";
import { SampleService, PlatesService } from "@/capabilities/plant-breeding/genotyping/data/genotyping-service";
import {
  VaultService,
  AccessionService,
  ViabilityService,
  RegenerationService,
  ExchangeService,
  MCPDService,
  GRINService,
  TaxonomyService,
  MTAService,
  QualityControlService,
  InventoryService,
  TraceabilityService,
  DispatchService,
  ProcessingService,
  WarehouseService,
} from "@/capabilities/seed-bank/data";
import { DUSService } from "@/capabilities/commercial/data/dus-testing";
import {
  VisionService,
  DiseaseService,
  CropHealthService,
  YieldPredictionService,
  ChatService,
} from "@/capabilities/ai/data";
import {
  AIConfigurationService,
} from "@/capabilities/administration/data/ai-configuration";
import {
  BackupService,
} from "@/capabilities/administration/data/backup";
import {
  ChatHealthService,
} from "@/capabilities/administration/data/chat-health";
import {
  DataDictionaryService,
} from "@/capabilities/administration/data/data-dictionary";
import {
  LanguageService,
} from "@/capabilities/administration/data/languages";
import {
  NotificationService,
} from "@/capabilities/administration/data/notifications";
import {
  OfflineSyncService,
} from "@/capabilities/administration/data/offline-sync";
import {
  PlatformCapabilityService,
} from "@/capabilities/administration/data/platform-capabilities";
import {
  ProfileService,
} from "@/capabilities/administration/data/profile";
import {
  SystemSettingsService,
} from "@/capabilities/administration/data/settings";
import {
  TeamManagementService,
} from "@/capabilities/administration/data/team-management";
import {
  WorkflowService,
} from "@/capabilities/administration/data/workflows";
import {
  AnalyticsService,
} from "@/capabilities/knowledge/data/analytics";
import {
  DataValidationService,
} from "@/capabilities/knowledge/data/data-validation";
import {
  GDDService,
} from "@/capabilities/knowledge/data/gdd";
import {
  ReportsService,
} from "@/capabilities/knowledge/data/reports";
import {
  StatisticsService,
} from "@/capabilities/knowledge/data/statistics";
import {
  DataVisualizationService,
} from "@/capabilities/knowledge/data/visualization";
import {
  AbioticStressService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/abiotic-stress";
import {
  BreedingPipelineService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/breeding-pipeline";
import {
  CrossingProjectsService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/crossing-projects";
import {
  DiseaseResistanceService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/disease-resistance";
import {
  NurseryManagementService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/nursery-management";
import {
  ParentSelectionService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/parent-selection";
import {
  PedigreeAnalysisService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/pedigree-analysis";
import {
  PerformanceRankingService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/performance-ranking";
import {
  ProgenyService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/progeny";
import {
  SeedlingBatchService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/seedling-batch";
import {
  SelectionDecisionsService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/selection-decisions";
import {
  VarietyComparisonService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/variety-comparison";
import {
  YieldPredictorService,
} from "@/capabilities/plant-breeding/breeding-workflows/data/yield-predictor";
import {
  GenomicSelectionService,
  QTLMappingService,
} from "@/capabilities/plant-breeding/genomic-analysis/data";
import {
  GeneticDiversityService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/genetic-diversity";
import {
  GeneticGainService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/genetic-gain";
import {
  GxEAnalysisService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/gxe-analysis";
import {
  MolecularBreedingService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/molecular-breeding";
import {
  PopulationGeneticsService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/population-genetics";
import {
  GermplasmCollectionService,
  GermplasmComparisonService,
  GermplasmSearchService,
} from "@/capabilities/plant-breeding/germplasm/data";
import {
  DoubledHaploidService,
} from "@/capabilities/simulation/data/doubled-haploid";
import {
  SpeedBreedingService,
} from "@/capabilities/simulation/data/speed-breeding";
import {
  StabilityAnalysisService,
} from "@/capabilities/plant-breeding/trials/data";
import {
  MarkerAssistedService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/marker-assisted";
import { BreedingValueService } from "@/capabilities/plant-breeding/breeding-workflows/data/breeding-value";
import { PhenotypeComparisonService } from "@/capabilities/plant-breeding/phenotyping/data/phenotype-comparison";
import { GermplasmAttributesService } from "@/capabilities/plant-breeding/phenotyping/data/attributes";
import { SeedRequestService } from "@/capabilities/seed-bank/data/requests";
import { WorkspacePreferencesService } from "@/capabilities/administration/data/workspace";
import { CrossingPlannerService } from "@/capabilities/plant-breeding/breeding-workflows/data/crossing-planner";
import { GenotypingService } from "@/capabilities/plant-breeding/genotyping/data/genotyping-service";
import {
  SampleTrackingService,
} from "@/capabilities/plant-breeding/genomic-analysis/data/sample-tracking";
import { GenomicsPipelineService } from "@/capabilities/plant-breeding/genomic-analysis/data/genomics-pipeline";
import {
  CollaborationService,
} from "@/capabilities/knowledge/data/collaboration";
import {
  DataSyncService,
} from "@/capabilities/knowledge/data/data-sync";
import {
  CollaborationHubService,
} from "@/capabilities/knowledge/data/hub";
import {
  FieldBookService,
  FieldLayoutService,
  FieldMapService,
  FieldPlanningService,
  HarvestPlannerService,
  HarvestService,
  PhenomicSelectionService,
  SpatialService,
  YieldMapService,
} from "@/capabilities/field-research/field/data";
import {
  TrialNetworkService,
  TrialSummaryService,
} from "@/capabilities/plant-breeding/trials/data";
import { TrialPlanningService } from "@/capabilities/plant-breeding/trials/data/trial-planning";
import {
  AgronomyService,
} from "@/capabilities/field-research/field/data/agronomy-service";
import {
  ClimateService,
} from "@/capabilities/field-research/field/data/climate";
import {
  CropCalendarService,
} from "@/capabilities/field-research/field/data/crop-calendar";
import {
  FieldEnvironmentService,
} from "@/capabilities/field-research/field/data/field-environment";
import {
  PhenologyService,
} from "@/capabilities/field-research/field/data/phenology";
import {
  WeatherService,
} from "@/capabilities/field-research/field/data/weather";
import { SensorService } from "@/capabilities/field-research/field/data/sensors";
import {
  LabelService,
} from "@/capabilities/field-research/field/data/labels";
import {
  PlotHistoryService,
} from "@/capabilities/field-research/field/data/plot-history";
import {
  QuickEntryService,
} from "@/capabilities/field-research/field/data/quick-entry";
import {
  LunarService,
} from "@/capabilities/field-research/field/data/lunar-service";
import {
  MarsService,
} from "@/capabilities/field-research/field/data/mars-service";
import {
  ResearchService,
} from "@/capabilities/field-research/field/data/research-service";
export * from "@/lib/api/core/types";
export * from "@/capabilities/knowledge/data";

// Re-export types for backward compatibility and ease of use
export * from "@/capabilities/field-research/field/data/field-layout";
export * from "@/capabilities/plant-breeding/trials/data/trial-summary";
export * from "@/capabilities/plant-breeding/trials/data/trial-planning";
export { GermplasmComparisonService } from "@/capabilities/plant-breeding/germplasm/data";
export * from "@/capabilities/plant-breeding/genomic-analysis/data/gxe-analysis";
export * from "@/capabilities/plant-breeding/genomic-analysis/data/genomic-selection";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/performance-ranking";
export * from "@/capabilities/plant-breeding/genomic-analysis/data/genetic-gain";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/pedigree-analysis";
export * from "@/capabilities/plant-breeding/genomic-analysis/data/qtl-mapping";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/selection-decisions";
import { SelectionIndexService } from "@/capabilities/plant-breeding/breeding-workflows/data/selection-index";
import { TrialDesignService } from "@/capabilities/plant-breeding/trials/data/trial-design";
import { SecurityService } from "@/capabilities/administration/data/security";
import { GenotypingResultsService } from "@/capabilities/plant-breeding/genotyping/data/genotyping-results";
import { GenomicMapService } from "@/capabilities/plant-breeding/genotyping/data/genomic-maps";
import { BiosimulationService } from "@/capabilities/simulation/data/biosimulation";
import { EconomicsService } from "@/capabilities/knowledge/data/economics";
import { CrossPredictionService } from "@/capabilities/plant-breeding/breeding-workflows/data/cross-prediction";
import { CalculatorService } from "@/capabilities/field-research/field/data/calculators";
import { API_URL } from '@/config';

class APIClient extends ApiClientCore {
  // ── Private backing fields ──────────────────────────────────────────────────
  // BrAPI Core
  private _programService?: ProgramService;
  private _locationService?: LocationService;
  private _seasonService?: SeasonService;
  private _germplasmService?: GermplasmService;
  private _observationService?: ObservationService;
  private _seedLotService?: SeedLotService;
  private _peopleService?: PeopleService;
  private _listService?: ListService;
  private _crossService?: CrossService;
  private _sampleService?: SampleService;

  // Seed Bank
  private _vaultService?: VaultService;
  private _accessionService?: AccessionService;
  private _viabilityService?: ViabilityService;
  private _regenerationService?: RegenerationService;
  private _exchangeService?: ExchangeService;
  private _mcpdService?: MCPDService;
  private _grinService?: GRINService;
  private _taxonomyService?: TaxonomyService;
  private _mtaService?: MTAService;
  private _qualityControlService?: QualityControlService;
  private _inventoryService?: InventoryService;
  private _traceabilityService?: TraceabilityService;
  private _dispatchService?: DispatchService;
  private _processingService?: ProcessingService;
  private _warehouseService?: WarehouseService;

  // Commercial
  private _dusService?: DUSService;

  // System
  private _notificationService?: NotificationService;
  private _profileService?: ProfileService;
  private _teamManagementService?: TeamManagementService;
  private _dataDictionaryService?: DataDictionaryService;
  private _offlineSyncService?: OfflineSyncService;
  private _aiConfigurationService?: AIConfigurationService;
  private _chatHealthService?: ChatHealthService;
  private _systemSettingsService?: SystemSettingsService;
  private _backupService?: BackupService;
  private _workflowService?: WorkflowService;
  private _languageService?: LanguageService;
  private _platformCapabilityService?: PlatformCapabilityService;

  // Knowledge
  private _knowledgeGraphService?: KnowledgeGraphService;
  private _researchAssetService?: ResearchAssetService;

  // AI
  private _visionService?: VisionService;
  private _diseaseService?: DiseaseService;
  private _cropHealthService?: CropHealthService;
  private _yieldPredictionService?: YieldPredictionService;
  private _chatService?: ChatService;

  // Phenotyping Extension
  private _eventsService?: EventsService;
  private _scalesService?: ScalesService;
  private _imagesService?: ImagesService;

  // Genotyping Extension
  private _platesService?: PlatesService;

  // Analytics
  private _dataValidationService?: DataValidationService;
  private _analyticsService?: AnalyticsService;
  private _dataVisualizationService?: DataVisualizationService;
  private _reportsService?: ReportsService;
  private _gddService?: GDDService;
  private _statisticsService?: StatisticsService;

  // Collaboration
  private _collaborationService?: CollaborationService;
  private _collaborationHubService?: CollaborationHubService;
  private _dataSyncService?: DataSyncService;

  // Phenotyping
  private _yieldMapService?: YieldMapService;
  private _spatialService?: SpatialService;
  private _trialNetworkService?: TrialNetworkService;
  private _harvestService?: HarvestService;
  private _fieldBookService?: FieldBookService;
  private _fieldMapService?: FieldMapService;
  private _trialPlanningService?: TrialPlanningService;
  private _fieldLayoutService?: FieldLayoutService;
  private _trialSummaryService?: TrialSummaryService;
  private _phenomicSelectionService?: PhenomicSelectionService;
  private _fieldPlanningService?: FieldPlanningService;
  private _harvestPlannerService?: HarvestPlannerService;

  // Breeding
  private _germplasmCollectionService?: GermplasmCollectionService;
  private _germplasmSearchService?: GermplasmSearchService;
  private _progenyService?: ProgenyService;
  private _parentSelectionService?: ParentSelectionService;
  private _geneticGainService?: GeneticGainService;
  private _geneticDiversityService?: GeneticDiversityService;
  private _pedigreeAnalysisService?: PedigreeAnalysisService;
  private _performanceRankingService?: PerformanceRankingService;
  private _selectionDecisionsService?: SelectionDecisionsService;
  private _qtlMappingService?: QTLMappingService;
  private _genomicSelectionService?: GenomicSelectionService;
  private _germplasmComparisonService?: GermplasmComparisonService;
  private _breedingPipelineService?: BreedingPipelineService;
  private _crossingProjectsService?: CrossingProjectsService;
  private _varietyComparisonService?: VarietyComparisonService;
  private _gxeAnalysisService?: GxEAnalysisService;
  private _molecularBreedingService?: MolecularBreedingService;
  private _markerAssistedService?: MarkerAssistedService;
  private _populationGeneticsService?: PopulationGeneticsService;
  private _stabilityAnalysisService?: StabilityAnalysisService;
  private _yieldPredictorService?: YieldPredictorService;
  private _speedBreedingService?: SpeedBreedingService;
  private _doubledHaploidService?: DoubledHaploidService;
  private _crossingPlannerService?: CrossingPlannerService;
  private _nurseryManagementService?: NurseryManagementService;
  private _seedlingBatchService?: SeedlingBatchService;
  private _diseaseResistanceService?: DiseaseResistanceService;
  private _abioticStressService?: AbioticStressService;
  private _genomicsPipelineService?: GenomicsPipelineService;
  private _breedingValueService?: BreedingValueService;
  private _phenotypeComparisonService?: PhenotypeComparisonService;
  private _selectionIndexService?: SelectionIndexService;
  private _crossPredictionService?: CrossPredictionService;
  private _biosimulationService?: BiosimulationService;

  // Genotyping
  private _genotypingService?: GenotypingService;
  private _sampleTrackingService?: SampleTrackingService;
  private _genotypingResultsService?: GenotypingResultsService;
  private _genomicMapService?: GenomicMapService;

  // Phase 4
  private _germplasmAttributesService?: GermplasmAttributesService;
  private _seedRequestService?: SeedRequestService;
  private _workspacePreferencesService?: WorkspacePreferencesService;

  // Core (Extracted)
  private _authService?: AuthService;
  private _globalSearchService?: GlobalSearchService;
  private _licensingService?: LicensingService;

  // Misc
  private _trialDesignService?: TrialDesignService;
  private _securityService?: SecurityService;
  private _fieldScannerService?: FieldScannerService;
  private _auditLogService?: AuditLogService;
  private _referencesService?: ReferencesService;
  private _ontologiesService?: OntologiesService;

  // Analytics extras
  private _economicsService?: EconomicsService;
  private _calculatorService?: CalculatorService;

  // Agronomy & IoT
  private _weatherService?: WeatherService;
  private _climateService?: ClimateService;
  private _cropCalendarService?: CropCalendarService;
  private _fieldEnvironmentService?: FieldEnvironmentService;
  private _phenologyService?: PhenologyService;
  private _agronomyService?: AgronomyService;
  private _sensorService?: SensorService;

  // Operations
  private _labelService?: LabelService;
  private _quickEntryService?: QuickEntryService;
  private _plotHistoryService?: PlotHistoryService;

  // Space Division
  private _marsService?: MarsService;
  private _lunarService?: LunarService;
  private _researchService?: ResearchService;

  // ── Constructor ─────────────────────────────────────────────────────────────
  constructor(config: { baseURL: string; token?: string }) {
    super(config.baseURL);
  }

  // ── Lazy getters ────────────────────────────────────────────────────────────
  // BrAPI Core
  get programService() { return (this._programService ??= new ProgramService(this)); }
  get locationService() { return (this._locationService ??= new LocationService(this)); }
  get seasonService() { return (this._seasonService ??= new SeasonService(this)); }
  get germplasmService() { return (this._germplasmService ??= new GermplasmService(this)); }
  get observationService() { return (this._observationService ??= new ObservationService(this)); }
  get seedLotService() { return (this._seedLotService ??= new SeedLotService(this)); }
  get peopleService() { return (this._peopleService ??= new PeopleService(this)); }
  get listService() { return (this._listService ??= new ListService(this)); }
  get crossService() { return (this._crossService ??= new CrossService(this)); }
  get sampleService() { return (this._sampleService ??= new SampleService(this)); }

  // Seed Bank
  get vaultService() { return (this._vaultService ??= new VaultService(this)); }
  get accessionService() { return (this._accessionService ??= new AccessionService(this)); }
  get viabilityService() { return (this._viabilityService ??= new ViabilityService(this)); }
  get regenerationService() { return (this._regenerationService ??= new RegenerationService(this)); }
  get exchangeService() { return (this._exchangeService ??= new ExchangeService(this)); }
  get mcpdService() { return (this._mcpdService ??= new MCPDService(this)); }
  get grinService() { return (this._grinService ??= new GRINService(this)); }
  get taxonomyService() { return (this._taxonomyService ??= new TaxonomyService(this)); }
  get mtaService() { return (this._mtaService ??= new MTAService(this)); }
  get qualityControlService() { return (this._qualityControlService ??= new QualityControlService(this)); }
  get inventoryService() { return (this._inventoryService ??= new InventoryService(this)); }
  get traceabilityService() { return (this._traceabilityService ??= new TraceabilityService(this)); }
  get dispatchService() { return (this._dispatchService ??= new DispatchService(this)); }
  get processingService() { return (this._processingService ??= new ProcessingService(this)); }
  get warehouseService() { return (this._warehouseService ??= new WarehouseService(this)); }

  // Commercial
  get dusService() { return (this._dusService ??= new DUSService(this)); }

  // System
  get notificationService() { return (this._notificationService ??= new NotificationService(this)); }
  get profileService() { return (this._profileService ??= new ProfileService(this)); }
  get teamManagementService() { return (this._teamManagementService ??= new TeamManagementService(this)); }
  get dataDictionaryService() { return (this._dataDictionaryService ??= new DataDictionaryService(this)); }
  get offlineSyncService() { return (this._offlineSyncService ??= new OfflineSyncService(this)); }
  get aiConfigurationService() { return (this._aiConfigurationService ??= new AIConfigurationService(this)); }
  get chatHealthService() { return (this._chatHealthService ??= new ChatHealthService(this)); }
  get systemSettingsService() { return (this._systemSettingsService ??= new SystemSettingsService(this)); }
  get backupService() { return (this._backupService ??= new BackupService(this)); }
  get workflowService() { return (this._workflowService ??= new WorkflowService(this)); }
  get languageService() { return (this._languageService ??= new LanguageService(this)); }
  get platformCapabilityService() { return (this._platformCapabilityService ??= new PlatformCapabilityService(this)); }

  // Knowledge
  get knowledgeGraphService() { return (this._knowledgeGraphService ??= new KnowledgeGraphService(this)); }
  get researchAssetService() { return (this._researchAssetService ??= new ResearchAssetService(this)); }

  // AI
  get visionService() { return (this._visionService ??= new VisionService(this)); }
  get diseaseService() { return (this._diseaseService ??= new DiseaseService(this)); }
  get cropHealthService() { return (this._cropHealthService ??= new CropHealthService(this)); }
  get yieldPredictionService() { return (this._yieldPredictionService ??= new YieldPredictionService(this)); }
  get chatService() { return (this._chatService ??= new ChatService(this)); }

  // Phenotyping Extension
  get eventsService() { return (this._eventsService ??= new EventsService(this)); }
  get scalesService() { return (this._scalesService ??= new ScalesService(this)); }
  get imagesService() { return (this._imagesService ??= new ImagesService(this)); }

  // Genotyping Extension
  get platesService() { return (this._platesService ??= new PlatesService(this)); }

  // Analytics
  get dataValidationService() { return (this._dataValidationService ??= new DataValidationService(this)); }
  get dataQualityService() { return this.dataValidationService; } // Alias for backward compatibility
  get analyticsService() { return (this._analyticsService ??= new AnalyticsService(this)); }
  get dataVisualizationService() { return (this._dataVisualizationService ??= new DataVisualizationService(this)); }
  get reportsService() { return (this._reportsService ??= new ReportsService(this)); }
  get gddService() { return (this._gddService ??= new GDDService(this)); }
  get statisticsService() { return (this._statisticsService ??= new StatisticsService(this)); }

  // Collaboration
  get collaborationService() { return (this._collaborationService ??= new CollaborationService(this)); }
  get collaborationHubService() { return (this._collaborationHubService ??= new CollaborationHubService(this)); }
  get dataSyncService() { return (this._dataSyncService ??= new DataSyncService(this)); }

  // Phenotyping
  get yieldMapService() { return (this._yieldMapService ??= new YieldMapService(this)); }
  get spatialService() { return (this._spatialService ??= new SpatialService(this)); }
  get trialNetworkService() { return (this._trialNetworkService ??= new TrialNetworkService(this)); }
  get harvestService() { return (this._harvestService ??= new HarvestService(this)); }
  get fieldBookService() { return (this._fieldBookService ??= new FieldBookService(this)); }
  get fieldMapService() { return (this._fieldMapService ??= new FieldMapService(this)); }
  get trialPlanningService() { return (this._trialPlanningService ??= new TrialPlanningService(this)); }
  get fieldLayoutService() { return (this._fieldLayoutService ??= new FieldLayoutService(this)); }
  get trialSummaryService() { return (this._trialSummaryService ??= new TrialSummaryService(this)); }
  get phenomicSelectionService() { return (this._phenomicSelectionService ??= new PhenomicSelectionService(this)); }
  get fieldPlanningService() { return (this._fieldPlanningService ??= new FieldPlanningService(this)); }
  get harvestPlannerService() { return (this._harvestPlannerService ??= new HarvestPlannerService(this)); }

  // Breeding
  get germplasmCollectionService() { return (this._germplasmCollectionService ??= new GermplasmCollectionService(this)); }
  get germplasmSearchService() { return (this._germplasmSearchService ??= new GermplasmSearchService(this)); }
  get progenyService() { return (this._progenyService ??= new ProgenyService(this)); }
  get parentSelectionService() { return (this._parentSelectionService ??= new ParentSelectionService(this)); }
  get geneticGainService() { return (this._geneticGainService ??= new GeneticGainService(this)); }
  get geneticDiversityService() { return (this._geneticDiversityService ??= new GeneticDiversityService(this)); }
  get pedigreeAnalysisService() { return (this._pedigreeAnalysisService ??= new PedigreeAnalysisService(this)); }
  get performanceRankingService() { return (this._performanceRankingService ??= new PerformanceRankingService(this)); }
  get selectionDecisionsService() { return (this._selectionDecisionsService ??= new SelectionDecisionsService(this)); }
  get qtlMappingService() { return (this._qtlMappingService ??= new QTLMappingService(this)); }
  get genomicSelectionService() { return (this._genomicSelectionService ??= new GenomicSelectionService(this)); }
  get germplasmComparisonService() { return (this._germplasmComparisonService ??= new GermplasmComparisonService(this)); }
  get breedingPipelineService() { return (this._breedingPipelineService ??= new BreedingPipelineService(this)); }
  get crossingProjectsService() { return (this._crossingProjectsService ??= new CrossingProjectsService(this)); }
  get varietyComparisonService() { return (this._varietyComparisonService ??= new VarietyComparisonService(this)); }
  get gxeAnalysisService() { return (this._gxeAnalysisService ??= new GxEAnalysisService(this)); }
  get molecularBreedingService() { return (this._molecularBreedingService ??= new MolecularBreedingService(this)); }
  get markerAssistedService() { return (this._markerAssistedService ??= new MarkerAssistedService(this)); }
  get populationGeneticsService() { return (this._populationGeneticsService ??= new PopulationGeneticsService(this)); }
  get stabilityAnalysisService() { return (this._stabilityAnalysisService ??= new StabilityAnalysisService(this)); }
  get yieldPredictorService() { return (this._yieldPredictorService ??= new YieldPredictorService(this)); }
  get speedBreedingService() { return (this._speedBreedingService ??= new SpeedBreedingService(this)); }
  get doubledHaploidService() { return (this._doubledHaploidService ??= new DoubledHaploidService(this)); }
  get crossingPlannerService() { return (this._crossingPlannerService ??= new CrossingPlannerService(this)); }
  get nurseryManagementService() { return (this._nurseryManagementService ??= new NurseryManagementService(this)); }
  get seedlingBatchService() { return (this._seedlingBatchService ??= new SeedlingBatchService(this)); }
  get diseaseResistanceService() { return (this._diseaseResistanceService ??= new DiseaseResistanceService(this)); }
  get abioticStressService() { return (this._abioticStressService ??= new AbioticStressService(this)); }
  get genomicsPipelineService() { return (this._genomicsPipelineService ??= new GenomicsPipelineService(this)); }
  get breedingValueService() { return (this._breedingValueService ??= new BreedingValueService(this)); }
  get phenotypeComparisonService() { return (this._phenotypeComparisonService ??= new PhenotypeComparisonService(this)); }
  get selectionIndexService() { return (this._selectionIndexService ??= new SelectionIndexService(this)); }
  get crossPredictionService() { return (this._crossPredictionService ??= new CrossPredictionService(this)); }
  get biosimulationService() { return (this._biosimulationService ??= new BiosimulationService(this)); }

  // Genotyping
  get genotypingService() { return (this._genotypingService ??= new GenotypingService(this)); }
  get sampleTrackingService() { return (this._sampleTrackingService ??= new SampleTrackingService(this)); }
  get genotypingResultsService() { return (this._genotypingResultsService ??= new GenotypingResultsService(this)); }
  get genomicMapService() { return (this._genomicMapService ??= new GenomicMapService(this)); }

  // Phase 4
  get germplasmAttributesService() { return (this._germplasmAttributesService ??= new GermplasmAttributesService(this)); }
  get seedRequestService() { return (this._seedRequestService ??= new SeedRequestService(this)); }
  get workspacePreferencesService() { return (this._workspacePreferencesService ??= new WorkspacePreferencesService(this)); }

  // Core (Extracted)
  get authService() { return (this._authService ??= new AuthService(this)); }
  get globalSearchService() { return (this._globalSearchService ??= new GlobalSearchService(this)); }
  get licensingService() { return (this._licensingService ??= new LicensingService(this)); }

  // Misc
  get trialDesignService() { return (this._trialDesignService ??= new TrialDesignService(this)); }
  get securityService() { return (this._securityService ??= new SecurityService(this)); }
  get fieldScannerService() { return (this._fieldScannerService ??= new FieldScannerService(this)); }
  get auditLogService() { return (this._auditLogService ??= new AuditLogService(this)); }
  get referencesService() { return (this._referencesService ??= new ReferencesService(this)); }
  get ontologiesService() { return (this._ontologiesService ??= new OntologiesService(this)); }

  // Analytics extras
  get economicsService() { return (this._economicsService ??= new EconomicsService(this)); }
  get calculatorService() { return (this._calculatorService ??= new CalculatorService(this)); }

  // Agronomy & IoT
  get weatherService() { return (this._weatherService ??= new WeatherService(this)); }
  get climateService() { return (this._climateService ??= new ClimateService(this)); }
  get cropCalendarService() { return (this._cropCalendarService ??= new CropCalendarService(this)); }
  get fieldEnvironmentService() { return (this._fieldEnvironmentService ??= new FieldEnvironmentService(this)); }
  get phenologyService() { return (this._phenologyService ??= new PhenologyService(this)); }
  get agronomyService() { return (this._agronomyService ??= new AgronomyService(this)); }
  get sensorService() { return (this._sensorService ??= new SensorService(this)); }

  // Operations
  get labelService() { return (this._labelService ??= new LabelService(this)); }
  get quickEntryService() { return (this._quickEntryService ??= new QuickEntryService(this)); }
  get plotHistoryService() { return (this._plotHistoryService ??= new PlotHistoryService(this)); }

  // Space Division
  get marsService() { return (this._marsService ??= new MarsService(this)); }
  get lunarService() { return (this._lunarService ??= new LunarService(this)); }
  get researchService() { return (this._researchService ??= new ResearchService(this)); }
}

export const apiClient = new APIClient({
  baseURL: API_URL
});

// ============ Service Exports ============
export * from "@/capabilities/plant-breeding/breeding-workflows/data/nursery-management";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/seedling-batch";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/disease-resistance";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/abiotic-stress";
export * from "@/capabilities/knowledge/data/analytics";
export * from "@/capabilities/knowledge/data/visualization";
export * from "@/capabilities/field-research/field/data/harvest-planner";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/variety-comparison";
export * from "@/capabilities/plant-breeding/genotyping/data/sample-tracking";
export * from "@/capabilities/seed-bank/data/warehouse";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/crossing-projects";
export * from "@/capabilities/plant-breeding/breeding-workflows/data/pedigree-analysis";
export * from "@/capabilities/plant-breeding/genomic-analysis/data/molecular";

// ============ Type Exports ============
export * from "@/capabilities/plant-breeding/breeding-workflows/data/types";
export * from "@/capabilities/seed-bank/data/types";
export * from "@/capabilities/seed-bank/data/inventory";

// ============ Legacy barrel placeholder types (E post-cleanup) ============
// These types were previously re-exported via the global barrel but belong to
// capability-owned domain/data contracts per ADR-004 §N. They are kept here as
// `any` placeholders so legacy pages remain type-checkable and render (empty
// state) until each capability migrates to its owned contract. Do not add new
// types here; new code must import from the owning capability.
export type FieldPlot = any;
export type FieldStudy = any;
export type HarvestRecord = any;
export type HarvestTask = any;
export type GSModel = any;
export type GEBVPrediction = any;
export type GSMethod = any;
export type GSSummary = any;
export type HaplotypeBlock = any;
export type Haplotype = any;
export type HaplotypeDiversitySummary = any;
export type HaplotypeStatistics = any;
export type BreedingScheme = any;
export type IntrogressionLine = any;
export type MolecularBreedingStatistics = any;
export type GOEnrichment = any;
export type GxEResult = any;
export type LDData = any;
export type PedigreeNode = any;
export type CrossingProject = any;
export type PedigreeIndividual = any;
export type PedigreeStats = any;
export type PedigreeRecord = any;
export type RankedEntry = any;
export type RankingStatistics = any;
export type ComparisonGermplasm = any;
export type ComparisonTrait = any;
export type Sample = any;
export type StressType = any;
export type ToleranceGene = any;
export type StressIndices = any;
export type SelectionCandidate = any;
export type SelectionStatistics = any;
export type VarietyData = any;
export type TrialInfo = any;
export type TopPerformer = any;
export type TraitSummaryItem = any;
export type LocationPerformance = any;
export type HaplotypeDiversitySummary2 = any;
