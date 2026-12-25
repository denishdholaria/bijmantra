/**
 * reevu-export — client-side chat session export.
 *
 * Purpose: let users take their REEVU conversation with them as Markdown
 * (per-message copy is on each bubble; this is the whole session).
 *
 * Non-responsibilities: no server round-trip, no trace/event dump (the
 * in-app ledger remains the audit surface), no format proliferation —
 * Markdown only.
 */

import type { ReevuMessage } from '@/platform/ai-runtime/useReevuChat'

function formatExportTimestamp(date: Date): string {
  return date.toLocaleString([], {
    year: 'numeric',
    month: 'short',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  })
}

function messageRoute(message: ReevuMessage): string | null {
  if (message.role !== 'assistant') return null
  const provider = message.metadata?.provider
  const model = message.metadata?.model
  if (provider && model) return `${provider} · ${model}`
  if (provider) return provider
  return null
}

export function buildReevuExportMarkdown(messages: ReevuMessage[]): string {
  const lines = [
    '# REEVU chat export',
    '',
    `Exported: ${formatExportTimestamp(new Date())}`,
    `Messages: ${messages.length}`,
    '',
    '---',
    '',
  ]

  for (const message of messages) {
    const who = message.role === 'user' ? 'User' : 'REEVU'
    const route = messageRoute(message)
    lines.push(
      `## ${who} · ${formatExportTimestamp(new Date(message.timestamp))}${route ? ` · ${route}` : ''}`,
      '',
      message.content.trim() || '(empty message)',
      '',
    )
  }

  lines.push('---', '', 'Exported from BijMantra REEVU. AI can make mistakes — verify with a specialist.')
  return lines.join('\n')
}

export function reevuExportFilename(now = new Date()): string {
  const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(now.getDate()).padStart(2, '0')}-${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(2, '0')}`
  return `reevu-chat-${stamp}.md`
}

/** Download the session as Markdown. Returns false (and does nothing) when empty. */
export function downloadReevuExport(messages: ReevuMessage[]): boolean {
  if (messages.length === 0) return false
  const blob = new Blob([buildReevuExportMarkdown(messages)], { type: 'text/markdown;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  try {
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = reevuExportFilename()
    document.body.appendChild(anchor)
    anchor.click()
    document.body.removeChild(anchor)
  } finally {
    URL.revokeObjectURL(url)
  }
  return true
}
