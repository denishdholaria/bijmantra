import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { StandardVariableForm } from './StandardVariableForm'
import { Label } from '@/components/ui/label'
import { fieldMeasurements, type FieldTrait } from '../../data/fieldMeasurements'

const selectClass = 'h-10 w-full rounded-md border border-input bg-background px-3'
const variableKey = ['field-standard-variables'] as const

export function StandardVariableEditor({ traits }: { traits: FieldTrait[] }) {
  const [open, setOpen] = useState(false)
  const [fieldId, setFieldId] = useState('')
  const [creating, setCreating] = useState(false)
  const client = useQueryClient()
  const variables = useQuery({ queryKey: variableKey, queryFn: ({ signal }) => fieldMeasurements.standardVariables(signal), enabled: open })
  const link = useMutation({
    mutationFn: ({ field, variable }: { field: string; variable: string }) => fieldMeasurements.mapFieldTrait(field, variable),
    onSuccess: async () => {
      setFieldId('')
      await client.invalidateQueries({ queryKey: ['field-traits'] })
    },
  })
  const field = traits.find(item => item.id === fieldId && !item.variable)
  const matching = variables.data?.filter(variable => variable.scale.unit === field?.unit) ?? []

  return <details open={open} onToggle={event => setOpen(event.currentTarget.open)} className="space-y-3 rounded-md border p-3">
    <summary className="cursor-pointer font-medium">Standard observation variables</summary>
    {variables.isPending && open && <p role="status">Loading observation variables…</p>}
    {variables.isError && <p role="alert" className="text-destructive">{variables.error.message}</p>}
    <Button type="button" variant="outline" size="sm" aria-expanded={creating} onClick={() => setCreating(!creating)}>
      {creating ? 'Close Variable Form' : 'Define Variable'}
    </Button>
    {creating && <StandardVariableForm onSaved={() => setCreating(false)} />}
    <form className="space-y-3" onSubmit={event => {
      event.preventDefault()
      const variable = String(new FormData(event.currentTarget).get('variable') ?? '')
      if (field && variable && !link.isPending) link.mutate({ field: field.id, variable })
    }}>
      <div><Label htmlFor="standard-variable-field">Unmapped field trait</Label><select id="standard-variable-field" value={field?.id ?? ''}
        onChange={event => setFieldId(event.target.value)} className={selectClass} required>
        <option value="">Choose a field trait</option>{traits.filter(item => !item.variable).map(item => <option key={item.id} value={item.id}>{item.name} ({item.unit})</option>)}
      </select></div>
      <div key={field?.id}><Label htmlFor="standard-variable-link">Approved variable</Label><select id="standard-variable-link" name="variable" className={selectClass} required disabled={!matching.length}>
        <option value="">Choose a variable</option>{matching.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
      </select></div>
      {field && variables.isSuccess && !matching.length && <p className="text-sm text-muted-foreground">Define a variable with the same unit of {field.unit} to link this trait.</p>}
      {link.isError && <p role="alert" className="text-destructive">{link.error.message}</p>}
      {link.isSuccess && <p role="status">Variable linked for new readings.</p>}
      <Button type="submit" disabled={!matching.length || link.isPending}>Link Variable</Button>
    </form>
  </details>
}
