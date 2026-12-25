import { useState, type FormEvent } from 'react'
import { Download, Wrench, X } from 'lucide-react'
import { Button } from '@/shared/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/shared/ui/dialog'
import { downloadToolArtifact, type ToolResult } from '@/platform/ai-runtime/reevu-agent'
import type { ReevuAttachment, useReevuChat } from '@/platform/ai-runtime/useReevuChat'

export type ToolControls = ReturnType<typeof useReevuChat>['toolControls']
const label = (name: string) => name.replace(/_/g, ' ').replace(/^./, c => c.toUpperCase())
const field = 'mt-1 h-10 w-full rounded-lg border bg-background px-2 text-sm font-normal text-foreground'

export function ReevuTools({ controls, attachments, disabled }: {
  controls: ToolControls
  attachments: ReevuAttachment[]
  disabled: boolean
}) {
  const { specs, plan, setPlan, allowTools, codex, advisory, discoveryFailed, retryDiscovery } = controls
  const [open, setOpen] = useState(false)
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const spec = specs.find(tool => tool.name === selected)
  const fields = spec?.input_schema.properties ?? {}
  const direct = plan.calls.length > 0
  const add = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (!spec || plan.calls.length >= 6) return
    const args: Record<string, unknown> = {}
    const data = new FormData(event.currentTarget)
    for (const [name, schema] of Object.entries(fields)) {
      const value = String(data.get(name) ?? '').trim()
      if (!value) continue
      if (schema.type === 'array') {
        try {
          const values: unknown = JSON.parse(value)
          if (!Array.isArray(values)) throw new Error()
          args[name] = values
        } catch {
          setError(`Enter a JSON array for ${label(name)}.`)
          return
        }
      } else {
        args[name] = schema.type === 'integer' || schema.type === 'number' ? Number(value) : value
      }
    }
    setPlan({ ...plan, calls: [...plan.calls, { name: spec.name, arguments: args }] })
    setSelected('')
    setOpen(false)
  }
  return (
    <div className="border-b border-slate-100 px-3 py-2 text-xs text-muted-foreground dark:border-slate-800">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        {codex && advisory && !direct ? (
          <select aria-label="Execution mode" className="h-9 bg-transparent font-semibold text-foreground"
            disabled={disabled} value={allowTools ? 'agent' : 'advisory'}
            onChange={event => setPlan({ calls: [], allowTools: event.target.value === 'agent' })}>
            <option value="agent">Codex agent</option>
            <option value="advisory">Advisory chat</option>
          </select>
        ) : (
          <strong>{direct || (!codex && !advisory) ? 'Direct tools' : allowTools ? 'Codex agent' : 'Advisory chat'}</strong>
        )}
        <button type="button" className="ml-auto flex min-h-9 items-center gap-1 font-semibold text-emerald-700 dark:text-emerald-300"
          disabled={disabled} onClick={() => setOpen(true)}>
          <Wrench className="size-3.5" />{direct ? 'Add step' : 'Tools'} ({specs.length})
        </button>
      </div>
      {direct && (
        <ol className="mb-1 flex flex-wrap gap-1">
          {plan.calls.map((call, index) => (
            <li key={index} className="flex items-center gap-1 rounded-lg bg-muted pl-2">
              {index + 1}. {label(call.name)}
              <button type="button" className="grid size-8 place-items-center" disabled={disabled}
                aria-label={`Remove step ${index + 1}`}
                onClick={() => setPlan({ ...plan, calls: plan.calls.filter((_, i) => index !== i) })}>
                <X className="size-3.5" />
              </button>
            </li>
          ))}
        </ol>
      )}
      <p>{direct ? 'Run the selected steps on the server without an AI provider.' :
        allowTools ? 'Codex can read authorized records. Your model receives context and tool results.' :
          advisory ? 'Your model receives shared context. Tool calls are off.' : 'Choose a tool to run without an AI provider.'}</p>
      <Dialog open={open} onOpenChange={value => { setOpen(value); setError('') }}>
        <DialogContent className="max-h-[85dvh] w-[calc(100%-1rem)] overflow-y-auto rounded-xl sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>Run tools directly</DialogTitle>
            <DialogDescription>Queue up to six steps, then send. The server runs them in order without an AI provider. Analysis tools can use the previous result.</DialogDescription>
          </DialogHeader>
          {discoveryFailed ? (
            <Button onClick={retryDiscovery}>Retry loading tools</Button>
          ) : !specs.length ? <p>No tools available.</p> : (
            <form onSubmit={add} className="grid min-w-0 gap-4">
              <label className="text-sm font-semibold">Tool
                <select aria-label="Tool" className={field} value={selected} onChange={event => { setSelected(event.target.value); setError('') }}>
                  <option value="">Select a tool</option>
                  {specs.map(tool => <option key={tool.name} value={tool.name}>{label(tool.name)}</option>)}
                </select>
              </label>
              {spec && <p className="text-sm text-muted-foreground">{spec.description}</p>}
              <div key={selected} className="grid min-w-0 gap-3 sm:grid-cols-2">
                {Object.entries(fields).map(([name, schema]) => {
                  const common = { name, 'aria-label': name === 'file_id' ? 'Attachment' : label(name), className: field, required: spec?.input_schema.required?.includes(name) }
                  const numeric = schema.type === 'number' || schema.type === 'integer'
                  return (
                    <label className="min-w-0 text-xs font-medium" key={name}>
                      {name === 'file_id' ? 'Attachment' : label(name)}{common.required && ' *'}
                      {name === 'file_id' ? (
                        <select {...common}>
                          <option value="">Automatic source</option>
                          {attachments.map(file => <option key={file.id} value={file.id}>{file.name}</option>)}
                        </select>
                      ) : schema.enum ? (
                        <select {...common}><option value="">Select</option>
                          {schema.enum.map(item => <option key={String(item)}>{String(item)}</option>)}
                        </select>
                      ) : schema.type === 'array' || name === 'text' ? (
                        <textarea {...common} className={field + ' min-h-20 py-2'}
                          placeholder={name === 'values' ? '[12, 19, 17]' : name === 'rows' ? '[{"yield": 5}]' : ''} />
                      ) : (
                        <input {...common} type={numeric ? 'number' : 'text'} min={schema.minimum} max={schema.maximum}
                          step={schema.type === 'integer' ? 1 : 'any'} />
                      )}
                    </label>
                  )
                })}
              </div>
              {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
              <Button type="submit" disabled={!spec || plan.calls.length >= 6 || disabled}>Add step {plan.calls.length + 1}</Button>
            </form>
          )}
        </DialogContent>
      </Dialog>
    </div>
  )
}

export function ReevuToolResults({ results }: { results?: ToolResult[] }) {
  if (!results?.length) return null
  return (
    <div className="mb-3 grid min-w-0 gap-2">
      {results.map(({ name, request_id, duration_ms, output, artifact, result_sha256, step }, index) => (
        <div key={index} className="min-w-0 rounded-lg border px-3 py-2 text-xs">
          <details>
            <summary className="cursor-pointer font-semibold">{label(name)} · {duration_ms} ms</summary>
            <p className="my-1 break-all text-muted-foreground">Request {request_id}{step && ` · Step ${step}`}</p>
            {result_sha256 && <p className="my-1 break-all text-muted-foreground">Result SHA-256 · {result_sha256}</p>}
            <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words">{JSON.stringify(output, null, 2)}</pre>
          </details>
          {artifact && (
            <Button size="sm" variant="outline" className="mt-2 max-w-full" onClick={() => downloadToolArtifact(artifact)}>
              <Download className="size-4" /><span className="truncate">Download {artifact.file_name}</span>
            </Button>
          )}
        </div>
      ))}
      <p className="text-xs text-muted-foreground">Tool results and downloads are available until you reload or sign out.</p>
    </div>
  )
}
