import { useId, useRef, useState } from 'react'
import { Input } from '@/shared/ui/input'
import { Label } from '@/shared/ui/label'
import { accessionCsvSha256, maxPassportExchangeCsvBytes } from '../../data/accessionCatalog'

type Check = 'idle' | 'checking' | 'match' | 'different' | 'invalid-size' | 'failed'

export function PassportSourceCheck({ expected }: { expected: string }) {
  const inputId = useId()
  const latest = useRef(0)
  const [check, setCheck] = useState<Check>('idle')

  async function verify(file?: File) {
    const selection = ++latest.current
    if (!file) return setCheck('idle')
    if (!file.size || file.size > maxPassportExchangeCsvBytes) return setCheck('invalid-size')
    setCheck('checking')
    try {
      const digest = await accessionCsvSha256(file)
      if (selection === latest.current) setCheck(digest === expected ? 'match' : 'different')
    } catch {
      if (selection === latest.current) setCheck('failed')
    }
  }

  return (
    <fieldset className="min-w-0 space-y-2 border-t pt-3 text-sm">
      <legend className="pr-2 font-medium">Verify source CSV</legend>
      <p className="text-muted-foreground" id={inputId + '-help'}>
        Choose the original import file. Your browser checks its SHA-256 locally without uploading the file.
      </p>
      <Label className="sr-only" htmlFor={inputId}>Original CSV file</Label>
      <Input id={inputId} type="file" accept=".csv,text/csv" aria-describedby={inputId + '-help'}
        onChange={event => void verify(event.currentTarget.files?.[0])} />
      {check === 'checking' && <p role="status">Checking file…</p>}
      {check === 'match' && <p role="status" className="font-medium">Exact match for this import batch.</p>}
      {check === 'different' && <p role="alert" className="text-destructive">
        This file differs from the imported CSV. Saving it again can change its encoding or line endings.
      </p>}
      {check === 'invalid-size' && <p role="alert" className="text-destructive">Choose a nonempty CSV of up to 2 MiB.</p>}
      {check === 'failed' && <p role="alert" className="text-destructive">Could not verify this file. Check file access and try again.</p>}
    </fieldset>
  )
}
