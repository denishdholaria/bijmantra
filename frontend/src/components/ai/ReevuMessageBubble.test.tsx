/**
 * @vitest-environment jsdom
 */

import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { ReevuMessageBubble } from './ReevuMessageBubble'

const baseMetadata = {
  provider: 'Google Gemini',
  model: 'gemini-flash-latest',
}

describe('ReevuMessageBubble trace visibility', () => {
  it('renders the run timeline inline for assistant messages on all viewports', () => {
    const { container } = render(
      <ReevuMessageBubble
        message={{
          id: 'm-1',
          role: 'assistant',
          content: 'Evidence-backed answer.',
          timestamp: new Date(),
          metadata: {
            ...baseMetadata,
            run_events: [
              {
                type: 'reevu_run',
                run_id: 'run-9',
                event: 'tool.completed',
                status: 'completed',
                title: 'Trial lookup completed',
                tool_name: 'get_trial_results',
              },
            ],
          },
        }}
      />,
    )

    // Trace must not sit behind a desktop-hiding wrapper (lg:hidden gate removed).
    expect(container.querySelector('.lg\\:hidden')).toBeNull()
    expect(screen.getByText('ReevuRun')).toBeInTheDocument()
    expect(screen.getAllByText('Trial lookup completed').length).toBeGreaterThanOrEqual(1)
  })

  it('shows per-turn evidence pills and gates provenance to the last bubble', () => {
    const message = {
      id: 'm-2',
      role: 'assistant' as const,
      content: 'Answer with evidence.',
      timestamp: new Date(),
      metadata: {
        ...baseMetadata,
        run_events: [
          {
            type: 'reevu_run' as const,
            run_id: 'run-9',
            event: 'tool.completed',
            status: 'completed',
            title: 'Tool done',
            tool_name: 'get_trial_results',
            evidence_count: 3,
            calculation_count: 1,
          },
        ],
      },
    }
    const { rerender } = render(<ReevuMessageBubble message={message} showProvenance={false} />)
    expect(screen.getByText('3 evidence')).toBeInTheDocument()
    expect(screen.getByText('1 calcs')).toBeInTheDocument()
    expect(screen.queryByText(/Google Gemini/)).toBeNull()

    rerender(<ReevuMessageBubble message={message} showProvenance />)
    expect(screen.getByText(/Google Gemini/)).toBeInTheDocument()
  })

  it('states honestly when no run trace was recorded', () => {
    render(
      <ReevuMessageBubble
        message={{
          id: 'm-3',
          role: 'assistant',
          content: 'Cached answer.',
          timestamp: new Date(),
          metadata: { ...baseMetadata },
        }}
      />,
    )
    expect(screen.getByText('No run trace recorded for this answer.')).toBeInTheDocument()
  })

  it('offers per-message copy on user and assistant bubbles', () => {
    render(
      <ReevuMessageBubble
        message={{
          id: 'm-5',
          role: 'user',
          content: 'Copy me precisely.',
          timestamp: new Date(),
        }}
      />,
    )
    expect(screen.getByRole('button', { name: /copy message/i })).toBeInTheDocument()
  })

  it('renders LaTeX math instead of raw delimiters', () => {
    const { container } = render(
      <ReevuMessageBubble
        message={{
          id: 'm-4',
          role: 'assistant',
          content: 'The equation $$6CO_2 + 6H_2O$$ drives yield.',
          timestamp: new Date(),
          metadata: { ...baseMetadata },
        }}
      />,
    )
    expect(container.querySelector('.katex')).not.toBeNull()
    expect(container.textContent).not.toContain('$$6CO_2')
  })
})
