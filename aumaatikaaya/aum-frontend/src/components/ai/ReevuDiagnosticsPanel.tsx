import { useEffect, useState } from 'react'

import { ApiClientCore } from '@/lib/api/core/client'
import { getReevuDiagnostics, type ReevuDiagnostics } from '@/platform/ai-runtime/reevu-diagnostics-client'

export function ReevuDiagnosticsPanel() {
  const [diagnostics, setDiagnostics] = useState<ReevuDiagnostics | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    const client = new ApiClientCore()
    getReevuDiagnostics(client)
      .then(setDiagnostics)
      .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Failed to load diagnostics'))
  }, [])

  if (error) {
    return <div role="alert">Diagnostics unavailable: {error}</div>
  }

  if (!diagnostics) {
    return <div>Loading diagnostics…</div>
  }

  return (
    <section aria-label="REEVU diagnostics">
      <h2>REEVU diagnostics</h2>
      <p>Provider: {diagnostics.provider.status}</p>
      <p>Tools: {diagnostics.tools.count}</p>
      <p>Conversations: {diagnostics.stores.conversations}</p>
      <p>Messages: {diagnostics.stores.messages}</p>
    </section>
  )
}