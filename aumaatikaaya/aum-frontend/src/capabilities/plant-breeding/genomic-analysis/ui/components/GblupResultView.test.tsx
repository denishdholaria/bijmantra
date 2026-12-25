import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { GblupResultView } from './GblupResultView'
import type { GblupResult } from '../../data/gblup-analysis'

describe('GblupResultView', () => {
  it('renders breeding values, PEV, reliability, and accuracy together', () => {
    const result: GblupResult = {
      genotype_ids: ['g0', 'g1'],
      fixed_effect_labels: ['intercept'],
      fixed_effects: [1],
      genomic_variance: 1,
      residual_variance: 1,
      variance_ratio: 1,
      restricted_log_likelihood: -1,
      iterations: 1,
      converged: true,
      boundary: false,
      kkt_residual: 0,
      breeding_values: [0.5, -0.25],
      pev: [0.1, 0.2],
      reliability: [0.9, 0.8],
      accuracy: [Math.sqrt(0.9), Math.sqrt(0.8)],
      grm_diagonal: [1, 1],
      prior_genetic_variance: [1, 1],
    }

    render(<GblupResultView result={result} />)

    expect(screen.getByRole('table')).toBeInTheDocument()
    expect(screen.getByText('g0')).toBeInTheDocument()
    expect(screen.getByText('0.500000')).toBeInTheDocument()
    expect(screen.getByText('0.100000')).toBeInTheDocument()
    expect(screen.getByText('0.900000')).toBeInTheDocument()
  })
})
