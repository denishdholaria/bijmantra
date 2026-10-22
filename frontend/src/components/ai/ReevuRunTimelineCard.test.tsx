/**
 * @vitest-environment jsdom
 */

import { fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import ReevuRunTimelineCard from './ReevuRunTimelineCard'

describe('ReevuRunTimelineCard', () => {
  it('renders the latest REEVU run event and expands timeline details', () => {
    render(
      <ReevuRunTimelineCard
        events={[
          {
            type: 'reevu_run',
            run_id: 'run-1',
            event: 'run.started',
            status: 'started',
            title: 'REEVU run started',
            detail: 'Scoping the request.',
          },
          {
            type: 'reevu_run',
            run_id: 'run-1',
            event: 'tool.completed',
            status: 'completed',
            title: 'Domain tool completed',
            detail: 'Tool output is available.',
            tool_name: 'get_trial_results',
            domains_involved: ['trials'],
            evidence_count: 3,
            calculation_count: 1,
          },
        ]}
      />,
    )

    expect(screen.getByText('ReevuRun')).toBeInTheDocument()
    // Q1 outcome language: generic backend title rewritten from counts.
    expect(screen.getAllByText('get_trial_results · 3 records · 1 calcs')).toHaveLength(2)
    expect(screen.getByText('2 records')).toBeInTheDocument()
    expect(screen.getByText('get_trial_results')).toBeInTheDocument()
    expect(screen.getByText('3 evidence refs')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Toggle REEVU run timeline' }))

    expect(screen.getByText('REEVU run started')).toBeInTheDocument()
    expect(screen.getByText('Scoping the request.')).toBeInTheDocument()
  })

  it('does not render without events', () => {
    const { container } = render(<ReevuRunTimelineCard events={[]} />)

    expect(container).toBeEmptyDOMElement()
  })

  it('tags indexed trace records and inspects one on click', () => {
    render(
      <ReevuRunTimelineCard
        events={[
          {
            type: 'reevu_run',
            run_id: 'run-2',
            event: 'tool.completed',
            status: 'completed',
            title: 'Trial lookup completed',
            tool_name: 'get_trial_results',
            duration_ms: 1200,
          },
          {
            type: 'reevu_run',
            run_id: 'run-2',
            event: 'run.started',
            status: 'started',
            title: 'Scoping request',
          },
        ]}
      />,
    )

    fireEvent.click(screen.getByRole('button', { name: 'Toggle REEVU run timeline' }))
    expect(screen.getByText('#1')).toBeInTheDocument()
    expect(screen.getByText('tool')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: /inspect trace record 1/i }))
    expect(screen.getByText('1.2s')).toBeInTheDocument()
    expect(screen.getAllByText('get_trial_results').length).toBeGreaterThanOrEqual(1)
  })

  it('pairs validation started/completed into one settled record', () => {
    render(
      <ReevuRunTimelineCard
        events={[
          {
            type: 'reevu_run',
            run_id: 'run-3',
            event: 'validation.started',
            status: 'started',
            title: 'Validating evidence',
          },
          {
            type: 'reevu_run',
            run_id: 'run-3',
            event: 'validation.completed',
            status: 'completed',
            title: 'Evidence validation complete',
          },
        ]}
      />,
    )

    // One lifecycle record, not two rows — the spinner must be gone.
    expect(screen.getByText('1 records')).toBeInTheDocument()
    expect(screen.getAllByRole('button', { name: /inspect trace record/i })).toHaveLength(1)
    expect(screen.getByRole('button', { name: /inspect trace record 1/i })).not.toContainHTML('animate-spin')
  })

  it('labels approval requests as waiting for confirmation with awaiting-since', () => {
    render(
      <ReevuRunTimelineCard
        events={[
          {
            type: 'reevu_run',
            run_id: 'run-4',
            event: 'approval.requested',
            status: 'required',
            title: 'Human approval gate',
            ts: '2026-09-16T10:00:00.000Z',
          },
        ]}
      />,
    )

    expect(screen.getByText('Waiting for confirmation')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: /inspect trace record 1/i }))
    expect(screen.getByText('Awaiting since')).toBeInTheDocument()
  })

  it('badges repeated tool failures as retries and flags truncated details', () => {
    const longDetail = `x`.repeat(400)
    render(
      <ReevuRunTimelineCard
        events={[
          {
            type: 'reevu_run',
            run_id: 'run-5',
            event: 'tool.failed',
            status: 'failed',
            title: 'Domain tool failed',
            tool_name: 'get_trial_results',
          },
          {
            type: 'reevu_run',
            run_id: 'run-5',
            event: 'tool.failed',
            status: 'failed',
            title: 'Domain tool failed',
            tool_name: 'get_trial_results',
            detail: longDetail,
          },
        ]}
      />,
    )

    expect(screen.getByText('retry 1/2')).toBeInTheDocument()
    expect(screen.getByText('truncated')).toBeInTheDocument()
  })
})
