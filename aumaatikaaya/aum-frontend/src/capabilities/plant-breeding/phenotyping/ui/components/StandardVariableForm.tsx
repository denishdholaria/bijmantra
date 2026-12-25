import { useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { fieldMeasurements } from '../../data/fieldMeasurements'

const selectClass = 'h-10 w-full rounded-md border border-input bg-background px-3'
const variableKey = ['field-standard-variables'] as const

export function StandardVariableForm({ initialName, reviewLabel, onSaved }: {
  initialName?: string
  reviewLabel?: string
  onSaved?: () => void
}) {
  const [reviewed, setReviewed] = useState(!reviewLabel)
  const client = useQueryClient()
  const traitsCatalog = useQuery({ queryKey: ['field-vocabulary', 'traits'], queryFn: ({ signal }) => fieldMeasurements.vocabulary('traits', signal) })
  const methods = useQuery({ queryKey: ['field-vocabulary', 'methods'], queryFn: ({ signal }) => fieldMeasurements.vocabulary('methods', signal) })
  const scales = useQuery({ queryKey: ['field-vocabulary', 'scales'], queryFn: ({ signal }) => fieldMeasurements.vocabulary('scales', signal) })
  const create = useMutation({
    mutationFn: fieldMeasurements.addStandardVariable,
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: variableKey })
      onSaved?.()
    },
  })
  function createVariable(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!reviewed || create.isPending) return
    const data = new FormData(event.currentTarget)
    create.mutate({ name: String(data.get('name')).trim(), trait_id: String(data.get('trait')),
      method_id: String(data.get('method')), scale_id: String(data.get('scale')) })
  }

  return <form className="space-y-3" onSubmit={createVariable}>
      <div><Label htmlFor="standard-variable-name">Variable name</Label><Input id="standard-variable-name" name="name" defaultValue={initialName} required maxLength={128} /></div>
      <div><Label htmlFor="standard-variable-trait">Vocabulary trait</Label><select id="standard-variable-trait" name="trait" onChange={() => setReviewed(!reviewLabel)} className={selectClass} required>
        <option value="">Choose a trait</option>{traitsCatalog.data?.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
      </select></div>
      <div><Label htmlFor="standard-variable-method">Measurement method</Label><select id="standard-variable-method" name="method" onChange={() => setReviewed(!reviewLabel)} className={selectClass} required>
        <option value="">Choose a method</option>{methods.data?.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
      </select></div>
      <div><Label htmlFor="standard-variable-scale">Numerical scale</Label><select id="standard-variable-scale" name="scale" onChange={() => setReviewed(!reviewLabel)} className={selectClass} required>
        <option value="">Choose a scale with a unit</option>{scales.data?.filter(item => item.data_type === 'Numerical' && item.unit).map(item => <option key={item.id} value={item.id}>{item.name} ({item.unit})</option>)}
      </select></div>
      {(traitsCatalog.isError || methods.isError || scales.isError) && <p role="alert" className="text-destructive">Unable to load the observation vocabulary.</p>}
      {create.isError && <p role="alert" className="text-destructive">{create.error.message}</p>}
      {reviewLabel && <label className="flex items-start gap-2">
        <input type="checkbox" checked={reviewed} onChange={event => setReviewed(event.target.checked)} />
        {reviewLabel}
      </label>}
      <Button type="submit" disabled={create.isPending || !reviewed}>{reviewLabel ? 'Record Variable' : 'Save Variable'}</Button>
    </form>
}
