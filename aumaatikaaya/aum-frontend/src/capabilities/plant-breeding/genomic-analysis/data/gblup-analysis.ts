import { authBearerHeader } from '@/platform/auth/current-token'

export interface GblupInput {
  genotype_ids: string[]
  grm: number[][]
  phenotype_genotype_ids: string[]
  phenotype_values: number[]
  fixed_effects: number[][]
  fixed_effect_labels: string[]
  init_genomic_variance?: number
  init_residual_variance?: number
  tolerance?: number
  max_iterations?: number
}

export interface GblupResult {
  genotype_ids: string[]
  fixed_effect_labels: string[]
  fixed_effects: number[]
  genomic_variance: number
  residual_variance: number
  variance_ratio: number
  restricted_log_likelihood: number
  iterations: number
  converged: boolean
  boundary: boolean
  kkt_residual: number
  breeding_values: number[]
  pev: number[]
  reliability: number[]
  accuracy: number[]
  grm_diagonal: number[]
  prior_genetic_variance: number[]
}

export interface AnalysisRunEvent {
  id: string
  actor_subject: string
  event_type: 'submitted' | 'succeeded' | 'failed'
  details: Record<string, unknown>
  created_at: number
}

export interface GblupAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: GblupInput
  result: GblupResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export interface ParsedGblupTsv {
  input: Omit<GblupInput, 'grm'>
  recordCount: number
  fixedEffectCount: number
}

export class GblupAnalysisError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly runId?: string,
  ) {
    super(message)
    this.name = 'GblupAnalysisError'
  }
}

function validateIdentifiers(values: string[], label: string): void {
  if (values.some((value) => value.length === 0 || value.trim() !== value)) {
    throw new Error(`${label} IDs must be non-empty and have no surrounding whitespace.`)
  }
  if (new Set(values).size !== values.length) {
    throw new Error(`${label} IDs must be unique.`)
  }
}

export function parseGblupTsv(text: string): ParsedGblupTsv {
  const normalized = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '')
  if (!normalized) throw new Error('Add a tab-separated phenotype table first.')

  const lines = normalized.split('\n')
  if (lines.some((line) => line.length === 0)) {
    throw new Error('Blank rows are not allowed in the phenotype table.')
  }
  const header = lines[0].split('\t')
  if (header[0] !== 'genotype_id' || header[1] !== 'phenotype') {
    throw new Error('The first two headers must be `genotype_id` and `phenotype`.')
  }
  const fixedLabels = header.slice(2)
  if (fixedLabels.some((label) => label.length === 0 || label.trim() !== label)) {
    throw new Error('Fixed-effect labels must be non-empty and trimmed.')
  }
  if (new Set(fixedLabels).size !== fixedLabels.length) {
    throw new Error('Fixed-effect labels must be unique.')
  }

  const phenotypeGenotypeIds: string[] = []
  const phenotypeValues: number[] = []
  const fixedEffects: number[][] = []
  const dataLines = lines.slice(1)
  if (dataLines.length === 0) throw new Error('Provide at least one phenotype record.')

  for (let rowIndex = 0; rowIndex < dataLines.length; rowIndex += 1) {
    const cells = dataLines[rowIndex].split('\t')
    if (cells.length !== fixedLabels.length + 2) {
      throw new Error(`Row ${rowIndex + 2} must contain genotype ID, phenotype, and ${fixedLabels.length} fixed effects.`)
    }
    phenotypeGenotypeIds.push(cells[0])
    const phenotype = Number(cells[1])
    if (!Number.isFinite(phenotype)) throw new Error(`Row ${rowIndex + 2} has a non-finite phenotype.`)
    phenotypeValues.push(phenotype)
    const row = cells.slice(2).map((cell, columnIndex) => {
      if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(cell)) {
        throw new Error(`Row ${rowIndex + 2}, effect ${fixedLabels[columnIndex]} is not numeric.`)
      }
      const value = Number(cell)
      if (!Number.isFinite(value)) throw new Error(`Row ${rowIndex + 2}, effect ${fixedLabels[columnIndex]} must be finite.`)
      return value
    })
    fixedEffects.push(row)
  }
  validateIdentifiers(phenotypeGenotypeIds, 'Genotype')

  return {
    input: {
      genotype_ids: [],
      phenotype_genotype_ids: phenotypeGenotypeIds,
      phenotype_values: phenotypeValues,
      fixed_effects: fixedEffects,
      fixed_effect_labels: fixedLabels,
    },
    recordCount: phenotypeGenotypeIds.length,
    fixedEffectCount: fixedLabels.length,
  }
}

async function request<T>(url: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  headers.set('accept', 'application/json')
  if (init?.body) headers.set('content-type', 'application/json')
  const authorization = authBearerHeader()
  if (authorization) headers.set('authorization', authorization)

  const response = await fetch(url, { ...init, headers })
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as
      | { error?: string; run_id?: string }
      | null
    throw new GblupAnalysisError(
      body?.error ?? `Analysis request failed (HTTP ${response.status}).`,
      response.status,
      body?.run_id,
    )
  }
  return (await response.json()) as T
}

export async function getGblupAnalysisRun(runId: string): Promise<GblupAnalysisRun> {
  return request<GblupAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

export async function submitGblupAnalysis(input: GblupInput): Promise<GblupAnalysisRun> {
  const submitted = await request<GblupAnalysisRun>('/api/v2/compute/gblup', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getGblupAnalysisRun(submitted.id)
}

export interface GblupCvInput {
  genotype_ids: string[]
  grm: number[][]
  phenotype_genotype_ids: string[]
  phenotype_values: number[]
  fixed_effects: number[][]
  fixed_effect_labels: string[]
  folds?: number
  repetitions?: number
  seed?: number
  init_genomic_variance?: number
  init_residual_variance?: number
  tolerance?: number
  max_iterations?: number
}

export interface GblupCvFoldPrediction {
  genotype_id: string
  predicted_breeding_value: number
  adjusted_phenotype: number
  pev: number
  reliability: number
  accuracy: number
}

export interface GblupCvMetrics {
  predictive_ability: number | null
  calibration_slope: number | null
  calibration_intercept: number | null
  bias: number | null
  rmse: number | null
  mae: number | null
  evaluated_genotypes: number
}

export interface GblupCvFoldResult {
  repetition: number
  fold: number
  status: 'succeeded' | 'failed'
  error?: string | null
  training_genotypes: number
  validation_genotypes: string[]
  training_observations: number
  validation_observations: number
  genomic_variance: number | null
  residual_variance: number | null
  fixed_effects: number[] | null
  fixed_effect_labels: string[]
  iterations: number | null
  converged: boolean | null
  boundary: boolean | null
  predictions: GblupCvFoldPrediction[]
  metrics: GblupCvMetrics | null
}

export interface GblupCvRepetitionResult {
  repetition: number
  folds: GblupCvFoldResult[]
  successful_folds: number
  failed_folds: number
  metrics: GblupCvMetrics | null
  evaluated_genotypes: number
}

export interface GblupCvAggregate {
  mean_predictive_ability: number | null
  std_predictive_ability: number | null
  mean_calibration_slope: number | null
  std_calibration_slope: number | null
  mean_bias: number | null
  mean_rmse: number | null
  mean_mae: number | null
  successful_folds: number
  failed_folds: number
  evaluated_genotypes: number
}

export interface GblupCvResult {
  n_folds: number
  n_repetitions: number
  seed: number
  result_schema_version: string
  repetitions: GblupCvRepetitionResult[]
  aggregate: GblupCvAggregate
  mean_predictive_ability: number | null
  std_predictive_ability: number | null
  predictive_ability: number | null
  calibration_slope: number | null
  bias: number | null
  rmse: number | null
  mae: number | null
}

export interface GblupCvAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: GblupCvInput
  result: GblupCvResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export async function getGblupCvAnalysisRun(runId: string): Promise<GblupCvAnalysisRun> {
  return request<GblupCvAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

export async function submitGblupCvAnalysis(input: GblupCvInput): Promise<GblupCvAnalysisRun> {
  const submitted = await request<GblupCvAnalysisRun>('/api/v2/compute/gblup-cv', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getGblupCvAnalysisRun(submitted.id)
}

export const submitGblupCrossValidation = submitGblupCvAnalysis

export interface GblupLfoInput extends GblupCvInput {
  genotype_family_ids: string[]
  family_assignment_source?: string
  sire_ids?: (string | null)[]
  dam_ids?: (string | null)[]
  min_family_size?: number
}

export interface GblupLfoRelationshipContext {
  validation_genotypes: number
  training_genotypes: number
  training_to_validation_grm_mean: number | null
  training_to_validation_grm_min: number | null
  training_to_validation_grm_max: number | null
  pedigree_parents_provided: boolean
  shared_sire_training_families: string[]
  shared_dam_training_families: string[]
  full_sib_training_families: string[]
  half_sib_training_families: string[]
  no_shared_known_parent_training_families: string[]
}

export interface GblupLfoFoldResult {
  family_id: string
  status: 'succeeded' | 'failed'
  error?: string | null
  training_genotypes: number
  validation_genotypes: string[]
  training_observations: number
  validation_observations: number
  genomic_variance: number | null
  residual_variance: number | null
  fixed_effects: number[] | null
  fixed_effect_labels: string[]
  iterations: number | null
  converged: boolean | null
  boundary: boolean | null
  predictions: GblupCvFoldPrediction[]
  metrics: GblupCvMetrics | null
  relationship_context: GblupLfoRelationshipContext
}

export interface GblupLfoResult {
  family_assignment_source: string
  result_schema_version: string
  min_family_size: number
  folds: GblupLfoFoldResult[]
  successful_families: number
  failed_families: number
  evaluated_families: number
  evaluated_genotypes: number
  pooled_metrics: GblupCvMetrics | null
  equal_family_weighted_metrics: GblupCvMetrics | null
  mean_predictive_ability: number | null
  std_predictive_ability: number | null
  predictive_ability: number | null
  calibration_slope: number | null
  bias: number | null
  rmse: number | null
  mae: number | null
}

export interface GblupLfoAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: GblupLfoInput
  result: GblupLfoResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export async function getGblupLfoAnalysisRun(runId: string): Promise<GblupLfoAnalysisRun> {
  return request<GblupLfoAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

export async function submitGblupLfoAnalysis(input: GblupLfoInput): Promise<GblupLfoAnalysisRun> {
  const submitted = await request<GblupLfoAnalysisRun>('/api/v2/compute/gblup-lfo', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getGblupLfoAnalysisRun(submitted.id)
}

export interface ForwardTimeCycleInput {
  cycle_id: string
  prediction_cutoff: number
  temporal_source?: string
}

export interface GblupForwardTimeInput {
  genotype_ids: string[]
  grm: number[][]
  phenotype_genotype_ids: string[]
  phenotype_values: number[]
  fixed_effects: number[][]
  fixed_effect_labels: string[]
  phenotype_cycle_ids: string[]
  phenotype_availability: number[]
  cycles: ForwardTimeCycleInput[]
  target_cycles?: string[]
  grm_availability_cutoff?: number
  grm_temporal_source?: string
  min_historical_observations?: number
  min_historical_genotypes?: number
  init_genomic_variance?: number
  init_residual_variance?: number
  tolerance?: number
  max_iterations?: number
}

export interface MultiEnvGblupInput {
  genotype_ids: string[]
  environment_ids: string[]
  grm: number[][]
  phenotype_genotype_ids: string[]
  phenotype_environment_ids: string[]
  phenotype_values: number[]
  fixed_effects: number[][]
  fixed_effect_labels: string[]
  init_genomic_variance?: number
  init_interaction_variance?: number
  init_residual_variance?: number
  tolerance?: number
  max_iterations?: number
}

export interface MultiEnvGblupResult {
  genotype_ids: string[]
  environment_ids: string[]
  fixed_effect_labels: string[]
  fixed_effects: number[]
  genomic_variance: number
  interaction_variance: number
  residual_variance: number
  restricted_log_likelihood: number
  iterations: number
  converged: boolean
  boundary: boolean
  kkt_residual: number
  main_effects: number[]
  interaction_effects: number[]
  combined_predictions: number[][]
  pev: number[][]
  reliability: number[][]
  grm_diagonal: number[]
  prior_genetic_variance: number[]
}

export interface MultiEnvGblupAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: MultiEnvGblupInput
  result: MultiEnvGblupResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export interface GblupForwardTimeWindowResult {
  target_cycle: string
  prediction_cutoff: number
  temporal_source: string
  status: 'succeeded' | 'failed'
  error?: string | null
  training_cycles: string[]
  historical_training_genotypes: number
  historical_training_observations: number
  future_prediction_genotypes: number
  future_candidate_genotypes: number
  genomic_variance: number | null
  residual_variance: number | null
  fixed_effects: number[] | null
  fixed_effect_labels: string[]
  iterations: number | null
  converged: boolean | null
  boundary: boolean | null
  predictions: GblupCvFoldPrediction[]
  overlap_summary: {
    previously_phenotyped_genotypes: number
    unphenotyped_candidate_genotypes: number
    evaluated_previously_phenotyped: number
    evaluated_unphenotyped_candidates: number
  }
  metrics: GblupCvMetrics | null
  previously_phenotyped_metrics: GblupCvMetrics | null
  unphenotyped_candidate_metrics: GblupCvMetrics | null
}

export interface GblupForwardTimeResult {
  result_schema_version: string
  cycles: string[]
  target_cycles: string[]
  windows: GblupForwardTimeWindowResult[]
  successful_windows: number
  failed_windows: number
  evaluated_windows: number
  pooled_metrics: GblupCvMetrics | null
  mean_predictive_ability: number | null
  std_predictive_ability: number | null
  mean_calibration_slope: number | null
  mean_bias: number | null
  mean_rmse: number | null
  mean_mae: number | null
}

export interface GblupForwardTimeAnalysisRun {
  id: string
  method_id: string
  method_version: string
  implementation_version: string
  input_sha256: string | null
  status: 'running' | 'succeeded' | 'failed'
  input: GblupForwardTimeInput
  result: GblupForwardTimeResult | null
  error: string | null
  submitted_at: number
  completed_at: number | null
  events: AnalysisRunEvent[]
}

export async function getMultiEnvGblupAnalysisRun(runId: string): Promise<MultiEnvGblupAnalysisRun> {
  return request<MultiEnvGblupAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

export async function submitMultiEnvGblupAnalysis(input: MultiEnvGblupInput): Promise<MultiEnvGblupAnalysisRun> {
  const submitted = await request<MultiEnvGblupAnalysisRun>('/api/v2/compute/gblup-multi-environment', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getMultiEnvGblupAnalysisRun(submitted.id)
}

export async function getGblupForwardTimeAnalysisRun(runId: string): Promise<GblupForwardTimeAnalysisRun> {
  return request<GblupForwardTimeAnalysisRun>(`/api/v2/compute/runs/${encodeURIComponent(runId)}`)
}

export async function submitGblupForwardTimeAnalysis(input: GblupForwardTimeInput): Promise<GblupForwardTimeAnalysisRun> {
  const submitted = await request<GblupForwardTimeAnalysisRun>('/api/v2/compute/gblup-forward-time', {
    method: 'POST',
    body: JSON.stringify(input),
  })
  return getGblupForwardTimeAnalysisRun(submitted.id)
}
