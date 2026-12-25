import { useState, type ReactNode } from 'react'
import { useAuthStore } from '@/platform/auth/auth'
import { Button } from '@/shared/ui/button'
import { AccessionReadDenied, accessionScope, canReadAccessions } from '../../hooks/useAccessionRead'

export function AccessionReadAccess({ children }: { children: ReactNode }) {
  const scope = useAuthStore(accessionScope)
  const canRead = useAuthStore(canReadAccessions)
  if (!canRead) return <p role="alert">Accession read permission is required to view these records.</p>
  return <Reader key={scope}>{children}</Reader>
}

function Reader({ children }: { children: ReactNode }) {
  const [denied, setDenied] = useState(false)
  if (denied) return <div role="alert">
    <p>Access to these accession records was denied. Check your organization and read permission.</p>
    <Button type="button" variant="outline" onClick={() => setDenied(false)}>Check access again</Button>
  </div>
  return <AccessionReadDenied.Provider value={() => setDenied(true)}>{children}</AccessionReadDenied.Provider>
}
