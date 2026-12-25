import { useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useAuthStore } from '@/platform/auth/auth'
import { accessionCatalogReader } from '@/capabilities/seed-bank'
import { StableCreateIdentity } from '@/shared/lib/uuid'
import { crossLineage, lineageKey, type CrossPlan } from '../../data/crossLineage'

const selectClass = 'w-full rounded-md border bg-background px-3 py-2 text-sm'

function Accessions({ name, label, initial = '', id }: { name: string; label: string; initial?: string; id: string }) {
  const [search, setSearch] = useState('')
  const [selected, setSelected] = useState(initial)
  const records = useQuery({
    queryKey: [...lineageKey, 'accessions', search],
    queryFn: () => accessionCatalogReader.list(search, 50, 0),
  })
  const options = records.data?.data.filter(row => row.lifecycle_status === 'active') ?? []
  const outsidePage = selected && !options.some(option => option.id === selected)
  const previous = useQuery({
    queryKey: [...lineageKey, 'accession', selected],
    queryFn: () => accessionCatalogReader.get(selected),
    enabled: Boolean(outsidePage),
  })
  return <div className="space-y-2">
    <label className="block text-sm" htmlFor={`${id}-search`}>Search {label.toLowerCase()}</label>
    <Input id={`${id}-search`} value={search} onChange={event => setSearch(event.target.value)} />
    <label className="block text-sm" htmlFor={id}>{label}</label>
    <select id={id} className={selectClass} name={name} required value={selected}
      onChange={event => setSelected(event.target.value)}>
      <option value="">Choose an accession</option>
      {outsidePage && <option value={selected}>{previous.data?.number ?? selected}</option>}
      {options.map(row => <option value={row.id} key={row.id}>{row.number}{row.name ? ` · ${row.name}` : ''}</option>)}
    </select>
    {records.isError && <p role="alert">Could not load accessions. <Button variant="link" type="button" onClick={() => void records.refetch()}>Retry</Button></p>}
  </div>
}

function AccessionLink({ id }: { id: string }) {
  const accession = useQuery({ queryKey: [...lineageKey, 'accession', id], queryFn: () => accessionCatalogReader.get(id) })
  return <Link className="underline" to={`/seed-bank/accessions/${id}`}>{accession.data?.number ?? id}</Link>
}

function displayTime(time: number) {
  const instant = new Date(time)
  return <time dateTime={instant.toISOString()}>{instant.toLocaleString()}</time>
}

function failure(error: Error | null) {
  return error && <p role="alert" className="text-sm text-destructive">{error.message}</p>
}

function values(event: FormEvent<HTMLFormElement>) {
  event.preventDefault()
  const form = new FormData(event.currentTarget)
  return (key: string) => String(form.get(key) ?? '').trim()
}

function PlanEditor({ onSaved }: { onSaved: (id: string) => void }) {
  const [identity] = useState(() => new StableCreateIdentity())
  const [projectId, setProjectId] = useState('')
  const query = useQueryClient()
  const projects = useQuery({ queryKey: [...lineageKey, 'projects'], queryFn: crossLineage.projects })
  const programs = useQuery({ queryKey: [...lineageKey, 'programs'], queryFn: crossLineage.programs })
  const register = useMutation({
    mutationFn: crossLineage.project,
    onSuccess: async project => {
      await query.invalidateQueries({ queryKey: [...lineageKey, 'projects'] })
      setProjectId(project.id)
    },
  })
  const create = useMutation({
    mutationFn: (data: { crossing_project_id: string; parent1_id: string; parent2_id: string }) =>
      crossLineage.create({ ...data, request_id: identity.get('plan', data).publicId }),
    onSuccess: (plan, input) => {
      identity.clear('plan', input)
      onSaved(plan.id)
    },
  })
  return <div className="space-y-4">
    <details className="rounded-md border p-4">
      <summary className="cursor-pointer font-medium">New crossing project</summary>
      <form className="mt-3 grid gap-3 sm:grid-cols-2" onSubmit={event => {
        const field = values(event)
        register.mutate({ name: field('name'), program_id: field('program') })
      }}>
        <label className="grid gap-1 text-sm">Project name<Input name="name" required maxLength={200} /></label>
        <label className="grid gap-1 text-sm">Breeding program
          <select className={selectClass} name="program" required defaultValue="">
            <option value="">Choose a program</option>
            {programs.data?.map(program => <option key={program.id} value={program.id}>{program.name}</option>)}
          </select>
        </label>
        <div><Button type="submit" disabled={register.isPending}>Save Crossing Project</Button></div>
        {failure(register.error ?? programs.error)}
      </form>
    </details>
    <form aria-label="Create cross plan" className="space-y-4 rounded-md border p-4" onSubmit={event => {
      const field = values(event)
      create.mutate({ crossing_project_id: field('project'), parent1_id: field('female'), parent2_id: field('male') })
    }}>
      <div className="grid gap-1 text-sm">
        <label htmlFor="lineage-project">Crossing project</label>
        <select id="lineage-project" className={selectClass} name="project" value={projectId} required onChange={event => setProjectId(event.target.value)}>
          <option value="">Choose a crossing project</option>
          {projects.data?.filter(project => project.program_id).map(project => <option key={project.id} value={project.id}>{project.name}</option>)}
        </select>
      </div>
      <p className="text-sm text-muted-foreground">Biparental cross with distinct female and male accessions.</p>
      <div className="grid gap-4 sm:grid-cols-2">
        <Accessions id="plan-female" label="Female parent" name="female" />
        <Accessions id="plan-male" label="Male parent" name="male" />
      </div>
      <Button type="submit" disabled={create.isPending}>Save Cross Plan</Button>
      {failure(create.error ?? projects.error)}
    </form>
  </div>
}

function PlanDetail({ plan, canWrite, refresh }: { plan: CrossPlan; canWrite: boolean; refresh: () => void }) {
  const [identity] = useState(() => new StableCreateIdentity())
  const history = useQuery({
    queryKey: [...lineageKey, plan.id, 'history'], queryFn: () => crossLineage.history(plan.id),
    enabled: Boolean(plan.execution),
  })
  const execute = useMutation({
    mutationFn: (data: { name: string; offspring_number: string; offspring_name?: string }) =>
      crossLineage.execute(plan.id, { ...data, request_id: identity.get('execute', data).publicId }),
    onSuccess: (_, input) => { identity.clear('execute', input); refresh() },
  })
  const correction = useMutation({
    mutationFn: (data: { parent1_id: string; parent2_id: string; reason: string; expected_revision: number }) =>
      crossLineage.correct(plan.id, { ...data, request_id: identity.get('correct', data).publicId }),
    onSuccess: (_, input) => { identity.clear('correct', input); refresh() },
  })
  const execution = plan.execution
  return <section aria-label="Cross plan detail" className="space-y-4 rounded-md border p-4">
    <div>
      <h2 className="text-lg font-semibold">{plan.project_name}</h2>
      <p>{execution ? 'Executed' : 'Pending execution'}</p>
      {displayTime(plan.created_at_ms)}
    </div>
    <dl className="grid gap-2 sm:grid-cols-2">
      <div><dt>Planned female parent</dt><dd><AccessionLink id={plan.parent1_id} /></dd></div>
      <div><dt>Planned male parent</dt><dd><AccessionLink id={plan.parent2_id} /></dd></div>
    </dl>
    {!execution && canWrite && <form className="grid gap-3" onSubmit={event => {
      const field = values(event)
      execute.mutate({ name: field('name'), offspring_number: field('number'), offspring_name: field('child') || undefined })
    }}>
      <label className="grid gap-1 text-sm">Executed cross name<Input name="name" required maxLength={200} /></label>
      <label className="grid gap-1 text-sm">Offspring accession number<Input name="number" required maxLength={200} /></label>
      <label className="grid gap-1 text-sm">Offspring name<Input name="child" maxLength={200} /></label>
      <div><Button type="submit" disabled={execute.isPending}>Record Execution</Button></div>
      {failure(execute.error)}
    </form>}
    {execution && <>
      <h3 className="font-semibold">{execution.name}</h3>
      <dl aria-label="Current pedigree" className="grid gap-2 sm:grid-cols-3">
        <div><dt>Offspring</dt><dd><AccessionLink id={execution.offspring_id} /></dd></div>
        <div><dt>Current female parent</dt><dd><AccessionLink id={execution.current_parent1_id} /></dd></div>
        <div><dt>Current male parent</dt><dd><AccessionLink id={execution.current_parent2_id} /></dd></div>
      </dl>
      {canWrite && <details className="rounded-md border p-3" key={execution.revision}>
        <summary className="cursor-pointer font-medium">Correct Parentage</summary>
        <form className="mt-3 space-y-3" onSubmit={event => {
          const field = values(event)
          correction.mutate({ parent1_id: field('female'), parent2_id: field('male'),
            expected_revision: execution.revision, reason: field('reason') })
        }}>
          <div className="grid gap-4 sm:grid-cols-2">
            <Accessions id="correct-female" label="Corrected female parent" name="female" initial={execution.current_parent1_id} />
            <Accessions id="correct-male" label="Corrected male parent" name="male" initial={execution.current_parent2_id} />
          </div>
          <label className="grid gap-1 text-sm">Correction reason<Input name="reason" required maxLength={500} /></label>
          <Button type="submit" disabled={correction.isPending}>Save Parentage Correction</Button>
          {failure(correction.error)}
        </form>
      </details>}
      <section aria-label="Parentage history" className="space-y-2">
        <h3 className="font-semibold">Parentage History</h3>
        <p>Execution recorded by {execution.actor.email || execution.actor.subject} · {displayTime(execution.executed_at_ms)}</p>
        {failure(history.error)}
        {history.data?.map(item => <div className="rounded-md border p-3" key={item.revision}>
          <h4 className="font-medium">Revision {item.revision}</h4>
          <p>{item.actor.email || item.actor.subject} · {displayTime(item.changed_at_ms)}</p>
          <p>{item.reason}</p>
          <p>Before <AccessionLink id={item.previous_parent1_id} /> × <AccessionLink id={item.previous_parent2_id} /></p>
          <p>After <AccessionLink id={item.parent1_id} /> × <AccessionLink id={item.parent2_id} /></p>
        </div>)}
      </section>
    </>}
  </section>
}

export function CrossLineage() {
  const [params, setParams] = useSearchParams()
  const selected = params.get('plan') ?? ''
  const permissions = useAuthStore(state => state.user?.permissions)
  const canWrite = permissions?.includes('germplasm:accession:write') ?? false
  const query = useQueryClient()
  const plans = useQuery({ queryKey: [...lineageKey, 'plans'], queryFn: crossLineage.list })
  const detail = useQuery({ queryKey: [...lineageKey, selected], queryFn: () => crossLineage.detail(selected), enabled: Boolean(selected) })
  function refresh() { void query.invalidateQueries({ queryKey: lineageKey }) }

  return <div className="mx-auto max-w-4xl space-y-5 p-4">
    <h1 className="text-2xl font-bold">Cross Plans and Pedigree</h1>
    {canWrite && <PlanEditor onSaved={id => { setParams({ plan: id }); refresh() }} />}
    {failure(plans.error ?? detail.error)}
    {plans.isPending && <p role="status">Loading cross plans…</p>}
    {plans.data?.length === 0 && <p>No cross plans recorded.</p>}
    {plans.data && plans.data.length > 0 && <section aria-label="Saved cross plans">
      <ul className="space-y-2">{plans.data.map(plan => <li key={plan.id} className="flex flex-wrap justify-between gap-2 rounded-md border p-3">
        <Link className="underline" to={`?plan=${plan.id}`}>{plan.execution?.name ?? plan.project_name}</Link>
        <span>{plan.execution ? 'Executed' : 'Pending'}</span>
      </li>)}</ul>
    </section>}
    {detail.data && <PlanDetail key={detail.data.id} plan={detail.data} canWrite={canWrite} refresh={refresh} />}
  </div>
}
