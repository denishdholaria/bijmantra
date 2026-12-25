/**
 * Domain-neutral display contracts for the Living Orrery.
 *
 * Values supplied to this model should be sourced by the relevant owning
 * capability. The visual mechanism has no authority to infer agronomic truth.
 */
export type CycleKind =
  | 'celestial'
  | 'seasonal'
  | 'phenology'
  | 'environment'
  | 'biotic-pressure'
  | 'abiotic-pressure'
  | 'management'
  | 'outcome';

export type EvidenceStatus =
  | 'observed'
  | 'derived'
  | 'modelled'
  | 'illustrative'
  | 'unavailable';

export type MechanismNode = {
  id: string;
  label: string;
  shortLabel: string;
  kind: CycleKind;
  description: string;
  angle: number;
  radius: number;
  status: EvidenceStatus;
  valueLabel: string;
  detail: string;
  sourceLabel: string;
};

export type MechanismLink = {
  id: string;
  from: string;
  to: string;
  label: string;
  explanation: string;
  status: EvidenceStatus;
};

export type SeasonalSnapshot = {
  id: string;
  title: string;
  dateLabel: string;
  phase: string;
  description: string;
  dayOfSeason: number;
};

/**
 * Carefully labelled illustrative narrative for exploring the interface.
 * This data is not a live forecast, astronomical ephemeris, pest model, or
 * crop-specific recommendation. Replace it only via typed source contracts.
 */
export const illustrativeNodes: MechanismNode[] = [
  {
    id: 'celestial',
    label: 'Celestial cycles',
    shortLabel: 'SKY',
    kind: 'celestial',
    description: 'Solar geometry and lunar cycle',
    angle: -90,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Solar geometry',
    detail:
      'Solar elevation and day length change across the year because of Earth’s axial tilt and orbital position. These influence the seasonal light and energy context; their local effects depend on latitude and date.',
    sourceLabel: 'Astronomical data source not connected',
  },
  {
    id: 'season',
    label: 'Seasonal window',
    shortLabel: 'SEASON',
    kind: 'seasonal',
    description: 'Season and local climatic regime',
    angle: -30,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Seasonal context',
    detail:
      'A seasonal window is a local climate and management context, not a universal calendar date. It should ultimately be grounded in location, historical climate, current conditions, and crop requirements.',
    sourceLabel: 'Local climate contract not connected',
  },
  {
    id: 'sowing',
    label: 'Sowing time',
    shortLabel: 'SOWING',
    kind: 'management',
    description: 'Chosen planting date and establishment conditions',
    angle: 30,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Management decision',
    detail:
      'Sowing date changes the environmental conditions encountered during establishment and later development. Whether a particular date improves yield depends on crop, genotype, location, soil moisture, management, and the season that follows.',
    sourceLabel: 'Field operation record not connected',
  },
  {
    id: 'phenology',
    label: 'Crop development',
    shortLabel: 'GROWTH',
    kind: 'phenology',
    description: 'Developmental stages and their timing',
    angle: 90,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Growth stage',
    detail:
      'Developmental stages are time-dependent and genotype-sensitive. The timing of flowering, fruiting, grain filling, or maturity shapes which environmental stresses overlap with sensitive stages.',
    sourceLabel: 'Phenology observations not connected',
  },
  {
    id: 'abiotic',
    label: 'Abiotic pressure',
    shortLabel: 'ABIOTIC',
    kind: 'abiotic-pressure',
    description: 'Heat, water, salinity, and other non-living stresses',
    angle: 150,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Environmental stress',
    detail:
      'Temperature extremes, water availability, salinity, wind, and other non-living factors may affect establishment, development, and yield. Pressure must be evaluated from relevant measurements and crop-specific thresholds.',
    sourceLabel: 'Environmental observations not connected',
  },
  {
    id: 'biotic',
    label: 'Biotic pressure',
    shortLabel: 'BIOTIC',
    kind: 'biotic-pressure',
    description: 'Pests, pathogens, weeds, and beneficial organisms',
    angle: 210,
    radius: 174,
    status: 'illustrative',
    valueLabel: 'Biological pressure',
    detail:
      'Pest and disease pressure varies with the organism, host stage, microclimate, landscape, and management. Weather can alter risk but does not, by itself, confirm infestation or disease.',
    sourceLabel: 'Crop protection observations not connected',
  },
];

export const illustrativeLinks: MechanismLink[] = [
  {
    id: 'sky-season',
    from: 'celestial',
    to: 'season',
    label: 'Seasonal forcing',
    explanation:
      'Solar geometry helps shape the annual pattern of incoming radiation and day length. Regional circulation, oceans, topography, and other drivers also shape climate.',
    status: 'illustrative',
  },
  {
    id: 'season-sowing',
    from: 'season',
    to: 'sowing',
    label: 'Planting window',
    explanation:
      'The seasonal context constrains planting opportunities through temperature, rainfall, soil moisture, and operational access. The mechanism does not choose a sowing date without crop- and location-specific evidence.',
    status: 'illustrative',
  },
  {
    id: 'sowing-growth',
    from: 'sowing',
    to: 'phenology',
    label: 'Developmental timing',
    explanation:
      'Sowing date affects the calendar placement of developmental stages, while genotype, temperature, water, and management influence the rate of development.',
    status: 'illustrative',
  },
  {
    id: 'growth-abiotic',
    from: 'phenology',
    to: 'abiotic',
    label: 'Stage × stress',
    explanation:
      'The same heat or water deficit can have different consequences depending on when it occurs relative to a crop’s sensitive developmental stages.',
    status: 'illustrative',
  },
  {
    id: 'season-biotic',
    from: 'season',
    to: 'biotic',
    label: 'Conditions × organisms',
    explanation:
      'Temperature, humidity, rainfall, and crop calendars can influence pest and pathogen development. Monitoring and organism-specific evidence are needed to estimate actual pressure.',
    status: 'illustrative',
  },
  {
    id: 'biotic-growth',
    from: 'biotic',
    to: 'phenology',
    label: 'Host interaction',
    explanation:
      'Pests and pathogens interact with host stage and susceptibility. The direction and magnitude of impact depend on the organism and observed conditions.',
    status: 'illustrative',
  },
];

export const illustrativeSnapshots: SeasonalSnapshot[] = [
  {
    id: 'window',
    title: 'The window opens',
    dateLabel: 'Season phase 01',
    phase: 'Preparation',
    description:
      'Celestial rhythms define a broad annual backdrop; local weather, soils, and crop requirements determine what that means on the ground.',
    dayOfSeason: 1,
  },
  {
    id: 'sowing',
    title: 'A decision enters time',
    dateLabel: 'Season phase 02',
    phase: 'Establishment',
    description:
      'A sowing decision places the crop on a particular environmental trajectory. The same variety planted at another time may experience a different sequence of stressors.',
    dayOfSeason: 25,
  },
  {
    id: 'growth',
    title: 'The living clock advances',
    dateLabel: 'Season phase 03',
    phase: 'Development',
    description:
      'Plants progress through stages as biology and environment interact. Observed phenology is more informative than a calendar assumption alone.',
    dayOfSeason: 70,
  },
  {
    id: 'risk',
    title: 'Pressures converge',
    dateLabel: 'Season phase 04',
    phase: 'Stress exposure',
    description:
      'A period of heat, water deficit, or elevated pest pressure matters according to its intensity, duration, and overlap with susceptible stages.',
    dayOfSeason: 105,
  },
  {
    id: 'outcome',
    title: 'Consequences become evidence',
    dateLabel: 'Season phase 05',
    phase: 'Outcome',
    description:
      'Yield and quality emerge from interacting factors. A defensible interpretation traces observations, management, uncertainty, and the method used to make a claim.',
    dayOfSeason: 140,
  },
];
