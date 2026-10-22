/**
 * Apex Analytics Dashboard
 * Comprehensive breeding analytics with AI insights
 * 
 * APEX FEATURE: Unified analytics dashboard showcasing all apex capabilities
 */

import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { cn } from '@/shared/lib/utils'
import { ModuleInfoMark } from '@/components/ModuleInfoMark'
import {
  GeneticGainChart,
  HeritabilityGauge,
  SelectionResponseChart,
  CorrelationHeatmap
} from '@/components/visualizations'
import { PresenceAvatars } from '@/components/collaboration'
import { apiClient } from '@/lib/api-client'
import {
  submitScientificJob,
  type ScientificJob,
} from '@/capabilities/plant-breeding/genomic-analysis/data/computeJobs'

// ============================================
// TYPES
// ============================================

interface GeneticGainData {
  year: number
  gain: number
  cumulative: number
  target: number
}

interface HeritabilityData {
  trait: string
  value: number
  se?: number
}

interface SelectionResponseData {
  generation: number
  mean: number
  variance: number
  selected: number
}

interface CorrelationMatrix {
  traits: string[]
  matrix: number[][]
}

interface AnalyticsSummary {
  total_trials: number
  active_studies: number
  germplasm_entries: number
  observations_this_month: number
  genetic_gain_rate: number
  data_quality_score: number
  selection_intensity: number
  breeding_cycle_days: number
}

interface QuickInsight {
  id: string
  type: string
  title: string
  description: string
  action_label?: string
  action_route?: string
  created_at: string
}

interface AnalyticsResponse {
  genetic_gain: GeneticGainData[]
  heritabilities: HeritabilityData[]
  selection_response: SelectionResponseData[]
  correlations: CorrelationMatrix
  summary: AnalyticsSummary
  insights: QuickInsight[]
}

interface ComputeJob {
  id: string;
  name: string;
  status: string;
  progress: number;
  engine: string;
}

/** Deterministic demo dataset (mulberry32, fixed seed): 8 individuals. */
function demoGblupInputs() {
  let seed = 20260918;
  const rand = () => {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const nSamples = 8;
  const nMarkers = 20;
  const genotypes: number[] = [];
  for (let i = 0; i < nSamples * nMarkers; i++) {
    const r = rand();
    genotypes.push(r < 0.25 ? 0 : r < 0.75 ? 1 : 2);
  }
  const phenotypes: number[] = [];
  for (let i = 0; i < nSamples; i++) {
    phenotypes.push(100 + (rand() * 40 - 20));
  }
  return { genotypes, nSamples, nMarkers, phenotypes, heritability: 0.35 };
}

// ============================================
// COMPONENTS
// ============================================

function StatCard({ 
  label, 
  value, 
  change, 
  icon,
  trend 
}: { 
  label: string
  value: string | number
  change?: number
  icon: string
  trend?: 'up' | 'down' | 'stable'
}) {
  return (
    <div className="bg-white dark:bg-gray-800 rounded-xl border border-gray-200 dark:border-gray-700 p-4">
      <div className="flex items-center justify-between mb-2">
        <span className="text-2xl">{icon}</span>
        {change !== undefined && (
          <span className={cn(
            'text-xs font-medium px-2 py-0.5 rounded-full',
            trend === 'up' && 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-400',
            trend === 'down' && 'bg-red-100 text-red-700 dark:bg-red-900/30 dark:text-red-400',
            trend === 'stable' && 'bg-gray-100 text-gray-700 dark:bg-gray-700 dark:text-gray-400'
          )}>
            {trend === 'up' && '↑'}{trend === 'down' && '↓'}{trend === 'stable' && '→'} {Math.abs(change)}%
          </span>
        )}
      </div>
      <div className="text-2xl font-bold text-gray-900 dark:text-white">
        {typeof value === 'number' ? value.toLocaleString() : value}
      </div>
      <div className="text-sm text-gray-500 dark:text-gray-400">{label}</div>
    </div>
  )
}

function QuickInsight({ 
  type, 
  title, 
  description, 
  action 
}: { 
  type: 'success' | 'warning' | 'info'
  title: string
  description: string
  action?: { label: string; onClick: () => void }
}) {
  const config = {
    success: { icon: '✅', bg: 'bg-green-50 dark:bg-green-900/20', border: 'border-green-200 dark:border-green-800' },
    warning: { icon: '⚠️', bg: 'bg-amber-50 dark:bg-amber-900/20', border: 'border-amber-200 dark:border-amber-800' },
    info: { icon: '💡', bg: 'bg-blue-50 dark:bg-blue-900/20', border: 'border-blue-200 dark:border-blue-800' }
  }

  const c = config[type]

  return (
    <div className={cn('rounded-lg border p-3', c.bg, c.border)}>
      <div className="flex items-start gap-2">
        <span className="text-lg">{c.icon}</span>
        <div className="flex-1">
          <div className="font-medium text-gray-900 dark:text-white text-sm">{title}</div>
          <div className="text-xs text-gray-600 dark:text-gray-400 mt-0.5">{description}</div>
          {action && (
            <button 
              onClick={action.onClick}
              className="text-xs text-amber-600 dark:text-amber-400 font-medium mt-1 hover:underline"
            >
              {action.label} →
            </button>
          )}
        </div>
      </div>
    </div>
  )
}

function ComputeStatus() {
  const [job, setJob] = useState<ScientificJob | null>(null)

  // The kernel runs server-side at registration: submit returns the computed
  // job inline. There is no legacy progress to poll.
  const runMutation = useMutation({
    mutationFn: () => {
      const demo = demoGblupInputs()
      return submitScientificJob({
        method: 'gblup',
        inputs: {
          kind: 'gblup',
          genotypes: demo.genotypes,
          nSamples: demo.nSamples,
          nMarkers: demo.nMarkers,
          phenotypes: demo.phenotypes,
          heritability: demo.heritability,
        },
      })
    },
    onSuccess: (response) => {
      setJob(response)
    },
  })

  const status = runMutation.isPending ? 'computing' : job ? 'completed' : 'idle'
  const gebvs = (job?.result as { values?: number[] } | undefined)?.values ?? []
  const meanGebv = gebvs.length > 0 ? gebvs.reduce((a, b) => a + b, 0) / gebvs.length : null

  return (
    <div className="bg-white dark:bg-gray-800 rounded-xl border border-gray-200 dark:border-gray-700 p-4">
      <div className="flex items-center justify-between mb-3">
        <h3 className="font-semibold text-gray-900 dark:text-white">Compute Cell</h3>
        <span className={cn(
          'text-xs px-2 py-0.5 rounded-full',
          status === 'idle' && 'bg-gray-100 text-gray-600 dark:bg-gray-700 dark:text-gray-400',
          status === 'computing' && 'bg-amber-100 text-amber-700 dark:bg-amber-900/30 dark:text-amber-400',
          status === 'completed' && 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-400'
        )}>
          {status === 'idle' && 'Ready'}
          {status === 'computing' && 'Computing...'}
          {status === 'completed' && 'Complete'}
        </span>
      </div>

      <div className="space-y-2 text-sm">
        <div className="flex items-center justify-between">
          <span className="text-gray-600 dark:text-gray-400">Authority</span>
          <span className="font-medium text-gray-900 dark:text-white">bij-cell-compute</span>
        </div>
        <div className="flex items-center justify-between">
          <span className="text-gray-600 dark:text-gray-400">Kernel</span>
          <span className="font-medium text-gray-900 dark:text-white">{job?.kernelVersion ?? '—'}</span>
        </div>
        <div className="flex items-center justify-between">
          <span className="text-gray-600 dark:text-gray-400">Inputs digest</span>
          <span className="font-mono text-xs text-gray-900 dark:text-white">
            {job ? `${job.inputsDigest.slice(0, 12)}…` : '—'}
          </span>
        </div>
        <div className="flex items-center justify-between">
          <span className="text-gray-600 dark:text-gray-400">Mean GEBV</span>
          <span className="font-medium text-gray-900 dark:text-white">
            {meanGebv !== null ? meanGebv.toFixed(3) : '—'}
          </span>
        </div>
      </div>

      <button
        onClick={() => runMutation.mutate()}
        disabled={status === 'computing' || runMutation.isPending}
        className={cn(
          'w-full mt-3 px-4 py-2 rounded-lg text-sm font-medium transition-colors',
          (status === 'computing')
            ? 'bg-gray-100 text-gray-400 cursor-not-allowed dark:bg-gray-700'
            : 'bg-amber-500 text-white hover:bg-amber-600'
        )}
      >
        {status === 'computing' ? 'Processing...' : 'Run GBLUP Analysis'}
      </button>
      <p className="text-xs text-gray-500 dark:text-gray-400 mt-2">
        Demo dataset (deterministic synthetic). Real analyses run versioned kernels with provenance.
      </p>
    </div>
  )
}

// ============================================
// MAIN COMPONENT
// ============================================

export default function ApexAnalytics() {
  const [activeTab, setActiveTab] = useState<'overview' | 'genetic' | 'phenotypic' | 'genomic'>('overview')
  const queryClient = useQueryClient()

  // Fetch analytics data from API
  const { data, isLoading, error } = useQuery<AnalyticsResponse>({
    queryKey: ['apex-analytics'],
    queryFn: () => apiClient.analyticsService.getAnalytics() as Promise<AnalyticsResponse>,
  })

  // Fetch REEVU summary
  const { data: reevuSummary } = useQuery<{ summary: string; key_metrics: Record<string, string> }>({
    queryKey: ['reevu-summary'],
    queryFn: () => apiClient.analyticsService.getReevuSummary() as Promise<{ summary: string; key_metrics: Record<string, string> }>,
  })

  if (isLoading) {
    return (
      <div className="p-6 flex items-center justify-center min-h-[400px]">
        <div className="text-center">
          <div className="w-12 h-12 border-4 border-amber-500 border-t-transparent rounded-full animate-spin mx-auto mb-4" />
          <p className="text-gray-500 dark:text-gray-400">Loading analytics...</p>
        </div>
      </div>
    )
  }

  if (error || !data) {
    return (
      <div className="p-12 text-center">
        <div className="text-6xl mb-4">⚠️</div>
        <h3 className="text-lg font-semibold text-red-600 mb-2">Error Loading Analytics</h3>
        <p className="text-muted-foreground mb-4">{error instanceof Error ? error.message : 'Failed to load analytics data'}</p>
        <button 
          className="px-4 py-2 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 transition-colors inline-flex items-center gap-2"
          onClick={() => queryClient.invalidateQueries({ queryKey: ['apex-analytics'] })}
        >
          <svg className="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
            <path d="M3 3v5h5" />
            <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
            <path d="M16 21h5v-5" />
          </svg>
          Retry
        </button>
      </div>
    )
  }

  // Transform data for charts
  const geneticGainData = data.genetic_gain.map(g => ({
    year: g.year,
    gain: g.gain,
    cumulative: g.cumulative,
    target: g.target
  }))

  const heritabilities = data.heritabilities.map(h => ({
    trait: h.trait,
    value: h.value
  }))

  const selectionResponse = data.selection_response.map(s => ({
    generation: s.generation,
    mean: s.mean,
    variance: s.variance,
    selected: s.selected
  }))

  const summary = {
    totalTrials: data.summary.total_trials,
    activeStudies: data.summary.active_studies,
    germplasmEntries: data.summary.germplasm_entries,
    observationsThisMonth: data.summary.observations_this_month,
    geneticGainRate: data.summary.genetic_gain_rate,
    dataQualityScore: data.summary.data_quality_score
  }

  return (
    <div className="p-6 space-y-6">
      {/* Header */}
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold text-gray-900 dark:text-white flex items-center gap-2">
            Apex Analytics
            <ModuleInfoMark
              title="Apex Analytics Dashboard"
              description="Comprehensive breeding analytics with AI-powered insights and server-side scientific computation"
              techStack={['Compute Cell', 'TensorFlow.js', 'D3.js']}
              dataSource="All breeding program data"
              computeEngine="Compute cell GBLUP + REEVU AI"
              apiEndpoint="/api/v2/analytics"
            />
          </h1>
          <p className="text-gray-500 dark:text-gray-400 mt-1">
            Breeding analytics powered by the compute cell & REEVU AI
          </p>
        </div>

        <div className="flex items-center gap-4">
          <PresenceAvatars
            users={[
              { id: '1', name: 'Dr. Sharma', email: '', color: '#ef4444' },
              { id: '2', name: 'Priya Patel', email: '', color: '#3b82f6' }
            ]}
            currentUserId="current"
          />
          <button className="px-4 py-2 bg-amber-500 text-white rounded-lg hover:bg-amber-600 transition-colors text-sm font-medium">
            Export Report
          </button>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex items-center gap-2 border-b border-gray-200 dark:border-gray-700">
        {[
          { id: 'overview', label: 'Overview', icon: '📊' },
          { id: 'genetic', label: 'Genetic Analysis', icon: '🧬' },
          { id: 'phenotypic', label: 'Phenotypic', icon: '🌾' },
          { id: 'genomic', label: 'Genomic', icon: '🔬' }
        ].map(tab => (
          <button
            key={tab.id}
            onClick={() => setActiveTab(tab.id as any)}
            className={cn(
              'px-4 py-2 text-sm font-medium border-b-2 transition-colors -mb-px',
              activeTab === tab.id
                ? 'border-amber-500 text-amber-600 dark:text-amber-400'
                : 'border-transparent text-gray-600 dark:text-gray-400 hover:text-gray-900 dark:hover:text-white'
            )}
          >
            {tab.icon} {tab.label}
          </button>
        ))}
      </div>

      {/* Summary Stats */}
      <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-6 gap-4">
        <StatCard label="Active Trials" value={summary.totalTrials} icon="🧪" change={14} trend="up" />
        <StatCard label="Studies" value={summary.activeStudies} icon="📋" change={8} trend="up" />
        <StatCard label="Germplasm" value={summary.germplasmEntries} icon="🌱" change={5} trend="up" />
        <StatCard label="Observations" value={summary.observationsThisMonth} icon="📝" change={23} trend="up" />
        <StatCard label="Genetic Gain" value={`${summary.geneticGainRate}%`} icon="📈" change={12} trend="up" />
        <StatCard label="Data Quality" value={`${summary.dataQualityScore}%`} icon="✅" change={-2} trend="down" />
      </div>

      {/* Main Content Grid */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        {/* Left Column - Charts */}
        <div className="lg:col-span-2 space-y-6">
          <GeneticGainChart data={geneticGainData} />
          
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <SelectionResponseChart data={selectionResponse} />
            <CorrelationHeatmap 
              traits={data.correlations.traits} 
              correlations={data.correlations.matrix}
            />
          </div>
        </div>

        {/* Right Column - Sidebar */}
        <div className="space-y-6">
          {/* Heritabilities */}
          <div className="bg-white dark:bg-gray-800 rounded-xl border border-gray-200 dark:border-gray-700 p-4">
            <h3 className="font-semibold text-gray-900 dark:text-white mb-4">Heritability Estimates</h3>
            <div className="grid grid-cols-2 gap-3">
              {heritabilities.map(h => (
                <HeritabilityGauge key={h.trait} trait={h.trait} value={h.value} />
              ))}
            </div>
          </div>

          {/* Compute Status */}
          <ComputeStatus />

          {/* Quick Insights */}
          <div className="bg-white dark:bg-gray-800 rounded-xl border border-gray-200 dark:border-gray-700 p-4">
            <h3 className="font-semibold text-gray-900 dark:text-white mb-4">Quick Insights</h3>
            <div className="space-y-3">
              {data.insights.map(insight => (
                <QuickInsight
                  key={insight.id}
                  type={insight.type as 'success' | 'warning' | 'info'}
                  title={insight.title}
                  description={insight.description}
                  action={insight.action_label ? { label: insight.action_label, onClick: () => {} } : undefined}
                />
              ))}
            </div>
          </div>
        </div>
      </div>

      {/* REEVU AI Summary */}
      <div className="bg-gradient-to-br from-amber-50 to-orange-50 dark:from-amber-900/20 dark:to-orange-900/20 rounded-xl p-5 border border-amber-200 dark:border-amber-800">
        <div className="flex items-start gap-3">
          <span className="text-3xl">🪷</span>
          <div>
            <div className="flex items-center gap-2 mb-2">
              <span className="font-semibold text-amber-800 dark:text-amber-300">
                REEVU Analysis Summary
              </span>
              <span className="text-xs bg-amber-200 dark:bg-amber-800 text-amber-800 dark:text-amber-200 px-2 py-0.5 rounded-full">
                AI Generated
              </span>
            </div>
            <p className="text-gray-700 dark:text-gray-300 leading-relaxed">
              {reevuSummary?.summary || `Namaste! 🙏 Your breeding program is performing exceptionally well this season. 
              The genetic gain of ${summary.geneticGainRate}% per year exceeds your target by 30%, driven primarily by 
              improved selection accuracy from genomic predictions. Would you like me to generate a detailed report?`}
            </p>
          </div>
        </div>
      </div>
    </div>
  )
}
