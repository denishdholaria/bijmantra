import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useAuthStore } from '@/platform/auth/auth'
import { ApiError } from '@/shared/lib/api-errors'
import { maxPlotImageBytes, plotImageDigest, plotImagePageSize, plotImageRead, plotImages, plotImageWrite, type PlotImageMetadata } from '../../data/plotImages'
import { PlotImagePreview } from './PlotImagePreview'

function plotImageScope({ authProvider, user }: ReturnType<typeof useAuthStore.getState>) {
  return user ? JSON.stringify([authProvider, user.id, user.tenant_id ?? user.organization_id]) : null
}

export function StudyPlotImages({ studyId, plot }: { studyId: string; plot: { id: string; name: string } }) {
  const canRead = useAuthStore(state => state.user?.permissions?.includes(plotImageRead) ?? false)
  const canWrite = useAuthStore(state => state.user?.permissions?.includes(plotImageWrite) ?? false)
  const scope = useAuthStore(plotImageScope)
  const [page, setPage] = useState(0)
  const [recover, setRecover] = useState(false)
  const [attempt, setAttempt] = useState<{ id: string; scope: string | null }>()
  const pending = useRef<{ key: string; id: string } | null>(null)
  const queryClient = useQueryClient()
  const queryKey = ['plot-images', scope, studyId, plot.id]
  const images = useQuery({
    queryKey: [...queryKey, page],
    queryFn: ({ signal }) => plotImages.list(studyId, plot.id, page, signal),
    enabled: canRead,
    retry: false,
  })
  const upload = useMutation({
    mutationFn: async ({ file, source, recoveryId }: { file: File; source: string; recoveryId?: string }) => {
      setAttempt(undefined)
      if (recoveryId !== undefined && !recoveryId) throw new Error('Enter the original upload request ID.')
      if (file.type !== 'image/png' || file.size === 0 || file.size > maxPlotImageBytes) {
        throw new Error('Choose a PNG image of up to 2 MiB.')
      }
      const writerScope = plotImageScope(useAuthStore.getState())
      const content = await plotImageDigest(file)
      const request = new Blob([JSON.stringify([writerScope, studyId, plot.id, source, content])])
      const key = 'plot-image:' + await plotImageDigest(request)
      if (plotImageScope(useAuthStore.getState()) !== writerScope) throw new Error('The active account or organization changed. Reopen this plot and retry.')
      let id = recoveryId
      if (id === undefined) {
        id = pending.current?.key === key ? pending.current.id : crypto.randomUUID()
        try {
          id = sessionStorage.getItem(key) ?? id
          sessionStorage.setItem(key, id)
        } catch {
          // The current attempt remains retryable without browser storage.
        }
        pending.current = { key, id }
      }
      setAttempt({ id, scope: writerScope })
      const saved = await plotImages.upload(studyId, plot.id, source, id, file, content,
        recoveryId === undefined ? 'upload' : 'recover')
      if (pending.current?.id === id) pending.current = null
      try {
        if (sessionStorage.getItem(key) === id) sessionStorage.removeItem(key)
      } catch {
        // The server has already acknowledged the upload.
      }
      return saved
    },
  })
  const download = useMutation({
    mutationFn: async (image: PlotImageMetadata) => {
      const blob = await plotImages.content(image)
      const { downloadBlob } = await import('@/shared/lib/spreadsheet')
      if (plotImageScope(useAuthStore.getState()) !== scope) throw new Error('The active account or organization changed. Reopen this plot and retry.')
      downloadBlob(blob, `plot-image-${image.id}.png`)
    },
  })

  if ((!canRead && !canWrite) || (images.error instanceof ApiError && images.error.statusCode === 501)) return null

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (upload.isPending) return
    const form = event.currentTarget
    const fields = new FormData(form)
    const file = fields.get('image')
    const source = String(fields.get('source') ?? '').trim()
    if (!(file instanceof File) || !source) return
    const recoveryId = recover ? String(fields.get('requestId') ?? '').trim().toLowerCase() : undefined
    upload.mutate({ file, source, recoveryId }, {
      onSuccess: () => {
        form.reset()
        setRecover(false)
        setAttempt(undefined)
        setPage(0)
        void queryClient.invalidateQueries({ queryKey })
      },
    })
  }

  return <Card role="region" aria-labelledby="plot-images-title">
    <CardHeader>
      <CardTitle id="plot-images-title">Plot Images</CardTitle>
      <CardDescription>Selected plot {plot.name}</CardDescription>
    </CardHeader>
    <CardContent className="space-y-4">
      {canWrite && <form onSubmit={submit} className="space-y-3">
        <fieldset disabled={upload.isPending} className="grid gap-3 sm:grid-cols-2">
          <div><Label htmlFor="plot-image-source">Capture source</Label><Input id="plot-image-source" name="source" maxLength={160} required /></div>
          <div><Label htmlFor="plot-image-file">PNG image</Label><Input id="plot-image-file" name="image" type="file" accept="image/png" required /></div>
          <label className="flex items-center gap-2 text-sm sm:col-span-2">
            <input type="checkbox" checked={recover} onChange={event => {
              setRecover(event.target.checked)
              upload.reset()
            }} />
            Recover an earlier upload
          </label>
          {recover && <div className="space-y-1 sm:col-span-2">
            <Label htmlFor="plot-image-request">Original upload request ID</Label>
            <Input id="plot-image-request" name="requestId" required maxLength={36} autoComplete="off"
              defaultValue={attempt?.scope === scope ? attempt.id : ''} />
            <p className="text-sm text-muted-foreground">Use the same account, plot, capture source and original PNG. Recovery cannot start a new upload.</p>
          </div>}
        </fieldset>
        <p className="text-sm text-muted-foreground">Up to 2 MiB and 2048 × 2048 pixels.</p>
        <Button type="submit" disabled={upload.isPending}>{upload.isPending ? 'Uploading…' : recover ? 'Recover plot image' : 'Upload plot image'}</Button>
        {upload.isError && <p role="alert" className="text-sm text-destructive">{upload.error.message}</p>}
        {(upload.isPending || upload.isError) && attempt?.scope === scope && <div className="space-y-1 text-sm">
          <p>Upload request ID <code className="break-all select-all">{attempt.id}</code></p>
          <p className="text-muted-foreground">Keep this ID to recover the upload from another tab or device.</p>
        </div>}
        {upload.isSuccess && <p role="status">Plot image saved.</p>}
      </form>}
      {canRead && <>
        {images.isPending && <p role="status">Loading plot images…</p>}
        {images.isError && <p role="alert" className="text-destructive">{images.error.message}</p>}
        {images.isSuccess && images.data.length === 0 && upload.isIdle && <p>No images recorded for this plot.</p>}
        {images.isSuccess && images.data.length > 0 && <ul className="divide-y">
          {images.data.slice(0, plotImagePageSize).map(image => <li key={image.id} className="space-y-1 py-3">
            <p className="font-medium">{image.capture_source}</p>
            <p className="text-sm">{image.width} × {image.height} px · {image.byte_length} bytes</p>
            <p className="break-all text-sm">Recorded by {image.actor_subject} on <time dateTime={new Date(image.uploaded_at_ms).toISOString()}>{new Date(image.uploaded_at_ms).toLocaleString()}</time></p>
            <details className="text-sm">
              <summary className="cursor-pointer text-primary">Image record</summary>
              <dl className="mt-2 grid gap-2 break-all rounded-md bg-muted p-3">
                <div><dt>Image ID</dt><dd><code>{image.id}</code></dd></div>
                <div><dt>Identity issuer</dt><dd>{image.actor_issuer}</dd></div>
                <div><dt>Content type</dt><dd>{image.content_type}</dd></div>
                <div><dt>SHA-256</dt><dd><code>{image.sha256}</code></dd></div>
              </dl>
            </details>
            <div className="flex flex-wrap gap-2">
              <PlotImagePreview image={image} />
              <Button type="button" variant="outline" disabled={download.isPending} onClick={() => download.mutate(image)}>Download image</Button>
            </div>
          </li>)}
        </ul>}
        {download.isError && <p role="alert" className="text-destructive">{download.error.message}</p>}
        {(page > 0 || (images.data?.length ?? 0) > plotImagePageSize) && <div className="flex gap-2">
          <Button type="button" variant="outline" disabled={page === 0} onClick={() => setPage(current => current - 1)}>Previous images</Button>
          <Button type="button" variant="outline" disabled={(images.data?.length ?? 0) <= plotImagePageSize} onClick={() => setPage(current => current + 1)}>Next images</Button>
        </div>}
      </>}
    </CardContent>
  </Card>
}
