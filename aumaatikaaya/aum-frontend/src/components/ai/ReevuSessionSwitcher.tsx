import { useEffect, useState } from 'react'

import { ApiClientCore } from '@/lib/api/core/client'
import {
  createReevuSession,
  listReevuSessions,
  switchReevuSession,
  type ReevuSession,
} from '@/platform/ai-runtime/reevu-diagnostics-client'

export function ReevuSessionSwitcher() {
  const [sessions, setSessions] = useState<ReevuSession[]>([])
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const refresh = async () => {
    const client = new ApiClientCore()
    try {
      setSessions(await listReevuSessions(client))
      setError(null)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load sessions')
    }
  }

  useEffect(() => {
    void refresh()
  }, [])

  const handleCreate = async () => {
    const client = new ApiClientCore()
    try {
      const session = await createReevuSession(client)
      setActiveSessionId(session.id)
      await refresh()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to create session')
    }
  }

  const handleSwitch = async (sessionId: string) => {
    const client = new ApiClientCore()
    try {
      const session = await switchReevuSession(client, sessionId)
      setActiveSessionId(session.id)
      setError(null)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to switch session')
    }
  }

  if (error) {
    return <div role="alert">{error}</div>
  }

  return (
    <section aria-label="REEVU sessions">
      <h2>REEVU sessions</h2>
      <button type="button" onClick={handleCreate}>New session</button>
      <ul>
        {sessions.map((session) => (
          <li key={session.id}>
            <button type="button" onClick={() => handleSwitch(session.id)}>
              {session.id}
            </button>
            {activeSessionId === session.id ? ' (active)' : ''}
          </li>
        ))}
      </ul>
    </section>
  )
}