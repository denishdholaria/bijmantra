/**
 * Germplasm Passport — Rust-backed accession identity read.
 * Frozen contract: `cell-shard-backend/boundary-germplasm/openapi/germplasm-v1.json`.
 *
 * Identity (mount-once, explicit user input wins — nav-params precedence):
 * `?publicId=<uuid>` (same identifier the germplasm detail flow carries) wins
 * over `?number=<accessionNumber>`; otherwise the curator-number lookup form
 * drives `GET /api/v2/germplasm/accessions/by-number/{number}` — the first
 * frontend consumer of that frozen operation. Read-only: no registration, no
 * edit, print, or export.
 */
import { useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useSearchParams } from 'react-router-dom'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Skeleton } from '@/components/ui/skeleton'
import { CopyButton } from '@/components/ui/copy-button'
import { FileText, Search, Globe, Dna, Leaf, Calendar, RefreshCw } from 'lucide-react'
import { readNavParam } from '@/shared/lib/nav-params'
import {
  BIOLOGICAL_STATUSES,
  STORAGE_TYPES,
  GermplasmApiError,
  formatGermplasmApiError,
  getGermplasmAccession,
  getGermplasmAccessionByNumber,
} from '@/capabilities/plant-breeding/germplasm/data/germplasmAccessions'

function codeLabel(code: string | undefined, table: { code: string; label: string }[]): string {
  if (!code) return '-'
  const found = table.find((row) => row.code === code)
  return found ? `${code} — ${found.label}` : code
}

interface PassportLookup {
  kind: 'publicId' | 'number'
  value: string
}

export function GermplasmPassport() {
  const [searchParams] = useSearchParams()
  // Mount-once seeding only; later URL changes never overwrite an explicit lookup.
  const [urlPublicId] = useState(() => readNavParam(searchParams, 'publicId'))
  const [urlNumber] = useState(() => readNavParam(searchParams, 'number'))
  const [lookup, setLookup] = useState<PassportLookup | null>(() => {
    if (urlPublicId) return { kind: 'publicId', value: urlPublicId }
    if (urlNumber) return { kind: 'number', value: urlNumber }
    return null
  })
  const [numberInput, setNumberInput] = useState(() => urlNumber)
  const queryClient = useQueryClient()

  const { data: accession, isLoading, error } = useQuery({
    queryKey: ['germplasm-passport', lookup?.kind, lookup?.value],
    queryFn: () =>
      lookup?.kind === 'publicId'
        ? getGermplasmAccession(lookup.value)
        : getGermplasmAccessionByNumber(lookup!.value),
    enabled: !!lookup?.value,
  })

  const apiError = error instanceof GermplasmApiError ? error : null
  const isNotFound = apiError?.code === 'not_found'
  const isBadId = apiError?.code === 'invalid_input'

  const submitNumberLookup = () => {
    const value = numberInput.trim()
    if (!value) return
    setLookup({ kind: 'number', value })
  }

  const taxon = accession ? [accession.genus, accession.species, accession.subtaxa].filter(Boolean).join(' ') : ''

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-3xl font-bold tracking-tight">Germplasm Passport</h1>
          <p className="text-muted-foreground">Accession identity read from the germplasm cell</p>
        </div>
      </div>

      <div className="grid gap-6 md:grid-cols-3">
        <Card>
          <CardHeader>
            <CardTitle>Lookup</CardTitle>
            <div className="space-y-2">
              <Label htmlFor="search-passport">Accession number</Label>
              <div className="relative">
                <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-muted-foreground" />
                <Input
                  id="search-passport"
                  placeholder="e.g. ACC-001"
                  value={numberInput}
                  onChange={(e) => setNumberInput(e.target.value)}
                  onKeyDown={(e) => { if (e.key === 'Enter') submitNumberLookup() }}
                  className="pl-9"
                />
              </div>
              <Button className="w-full" onClick={submitNumberLookup}>Look up passport</Button>
              <p className="text-xs text-muted-foreground">
                Curator-assigned number (MCPD ACCENUMB), resolved by the cell. Or{' '}
                <Link className="underline" to="/germplasm">browse the registry</Link>.
              </p>
            </div>
          </CardHeader>
        </Card>

        <Card className="md:col-span-2">
          <CardHeader>
            <div className="flex items-center justify-between">
              <div>
                <CardTitle>{accession ? (accession.accessionName || accession.accessionNumber) : 'Passport'}</CardTitle>
                {accession && (
                  <CardDescription className="flex items-center gap-1">
                    <span className="font-mono">{accession.accessionNumber}</span>
                    <CopyButton value={accession.publicId} label="accession public ID" />
                  </CardDescription>
                )}
              </div>
            </div>
          </CardHeader>
          <CardContent>
            {!lookup && (
              <p className="text-center text-muted-foreground py-8">Enter an accession number to view its passport</p>
            )}
            {lookup && isLoading && (
              <div className="space-y-3">
                <Skeleton className="h-8 w-2/3" />
                <Skeleton className="h-32 w-full" />
              </div>
            )}
            {lookup && !isLoading && (error || !accession) && (
              <div className="text-center space-y-3 py-8">
                <div className="text-6xl mb-4">🌱</div>
                <h2 className="text-2xl font-bold">
                  {isNotFound ? 'Accession Not Found' : isBadId ? 'Invalid Accession Reference' : 'Error Loading Passport'}
                </h2>
                <p className="text-muted-foreground">
                  {isNotFound
                    ? 'No accession with that number or id exists for this tenant.'
                    : isBadId
                      ? 'The reference is not valid. Passport lookups take a curator-assigned accession number or a cell-issued UUIDv7 public id.'
                      : formatGermplasmApiError(error)}
                </p>
                {apiError && (
                  <div className="flex flex-wrap gap-2 justify-center">
                    <Badge variant="outline">code: {apiError.code}</Badge>
                    <Badge variant="outline">status: {apiError.status}</Badge>
                  </div>
                )}
                {!isNotFound && !isBadId && (
                  <Button
                    variant="outline"
                    onClick={() => queryClient.invalidateQueries({ queryKey: ['germplasm-passport', lookup?.kind, lookup?.value] })}
                  >
                    <RefreshCw className="h-4 w-4 mr-2" /> Retry
                  </Button>
                )}
              </div>
            )}
            {lookup && !isLoading && accession && (
              <div className="space-y-6">
                <div className="grid gap-4 md:grid-cols-2">
                  <div className="space-y-3">
                    <div className="flex items-center gap-2"><Leaf className="h-4 w-4 text-green-500" /><span className="text-sm font-medium">Taxon:</span><span className="text-sm italic">{taxon || '-'}</span></div>
                    <div className="flex items-center gap-2"><Globe className="h-4 w-4 text-blue-500" /><span className="text-sm font-medium">Origin:</span><span className="text-sm font-mono">{accession.originCountry || '-'}</span></div>
                    <div className="flex items-center gap-2"><Calendar className="h-4 w-4 text-orange-500" /><span className="text-sm font-medium">Acquired:</span><span className="text-sm font-mono">{accession.acquisitionDate || '-'}</span></div>
                  </div>
                  <div className="space-y-3">
                    <div className="flex items-center gap-2"><FileText className="h-4 w-4 text-purple-500" /><span className="text-sm font-medium">Institute:</span><span className="text-sm font-mono">{accession.instituteCode || '-'}</span></div>
                    <div className="flex items-center gap-2"><Dna className="h-4 w-4 text-pink-500" /><span className="text-sm font-medium">Storage:</span><span className="text-sm">{codeLabel(accession.storageType, STORAGE_TYPES)}</span></div>
                    <div className="flex items-center gap-2"><span className="text-sm font-medium">Biological status:</span><span className="text-sm">{codeLabel(accession.biologicalStatus, BIOLOGICAL_STATUSES)}</span></div>
                  </div>
                </div>
                <div>
                  <p className="text-sm font-medium mb-2">Pedigree</p>
                  <p className="text-sm text-muted-foreground p-3 bg-accent rounded-lg font-mono">
                    {accession.pedigreeRefs.length > 0 ? accession.pedigreeRefs.join('; ') : '—'}
                  </p>
                </div>
              </div>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
