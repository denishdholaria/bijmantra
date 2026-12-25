/**
 * @vitest-environment jsdom
 */

import { describe, expect, it } from 'vitest'
import {
  buildReevuExportMarkdown,
  downloadReevuExport,
  reevuExportFilename,
} from '@/platform/ai-runtime/reevu-export'
import type { ReevuMessage } from '@/platform/ai-runtime/useReevuChat'

function message(overrides: Partial<ReevuMessage>): ReevuMessage {
  return {
    id: 'm-1',
    role: 'user',
    content: 'Hello',
    timestamp: new Date('2026-09-16T10:00:00Z'),
    ...overrides,
  } as ReevuMessage
}

describe('reevu-export', () => {
  it('builds Markdown with roles, content, route, and disclaimer', () => {
    const markdown = buildReevuExportMarkdown([
      message({ id: 'u1', role: 'user', content: 'What is photosynthesis?' }),
      message({
        id: 'a1',
        role: 'assistant',
        content: 'Light into sugar.',
        metadata: { provider: 'NVIDIA NIM', model: 'nemotron' },
      }),
    ])

    expect(markdown).toContain('# REEVU chat export')
    expect(markdown).toContain('## User')
    expect(markdown).toContain('What is photosynthesis?')
    expect(markdown).toContain('## REEVU')
    expect(markdown).toContain('NVIDIA NIM · nemotron')
    expect(markdown).toContain('Light into sugar.')
    expect(markdown).toContain('verify with a specialist')
  })

  it('produces a stable dated filename', () => {
    expect(reevuExportFilename(new Date('2026-09-16T10:05:00'))).toBe('reevu-chat-20260916-1005.md')
  })

  it('refuses to download an empty session', () => {
    expect(downloadReevuExport([])).toBe(false)
  })
})
