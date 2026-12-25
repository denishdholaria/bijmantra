import { platformTransport } from '@/platform/auth/transport'

const root = '/api/v2/germplasm'
const plans = `${root}/lineage/plans`
const planPath = (id: string) => `${plans}/${encodeURIComponent(id)}`
export const lineageKey = ['cross-lineage'] as const

interface Actor { issuer: string; subject: string; email: string }
interface Project { id: string; name: string; program_id: string | null }
interface Program { id: string; name: string }
export interface CrossExecution {
  cross_id: string
  offspring_id: string
  offspring_number: string
  name: string
  current_parent1_id: string
  current_parent2_id: string
  revision: number
  actor: Actor
  executed_at_ms: number
}
export interface CrossPlan {
  id: string
  project_name: string
  parent1_id: string
  parent2_id: string
  created_by: Actor
  created_at_ms: number
  execution: CrossExecution | null
}
export interface ParentageCorrection {
  revision: number
  previous_parent1_id: string
  previous_parent2_id: string
  parent1_id: string
  parent2_id: string
  actor: Actor
  reason: string
  changed_at_ms: number
}

interface Parentage { parent1_id: string; parent2_id: string }

export const crossLineage = {
  list: () => platformTransport.get<CrossPlan[]>(plans),
  detail: (id: string) => platformTransport.get<CrossPlan>(planPath(id)),
  projects: () => platformTransport.get<Project[]>(`${root}/crossing-projects?limit=100`),
  programs: () => platformTransport.get<Program[]>('/api/v2/core/programs?limit=100'),
  project: (input: { name: string; program_id: string }) =>
    platformTransport.post<Project>(`${root}/crossing-projects`, input),
  create: (input: Parentage & { crossing_project_id: string; request_id: string }) =>
    platformTransport.post<CrossPlan>(plans, { ...input, method: 'BIPARENTAL' }),
  execute: (id: string, input: { request_id: string; name: string; offspring_number: string; offspring_name?: string }) =>
    platformTransport.post<CrossExecution>(`${planPath(id)}/execute`, input),
  correct: (id: string, input: Parentage & { request_id: string; reason: string; expected_revision: number }) =>
    platformTransport.post<ParentageCorrection>(`${planPath(id)}/corrections`, input),
  history: (id: string) => platformTransport.get<ParentageCorrection[]>(`${planPath(id)}/corrections`),
}

export interface PedigreeNode {
  id: string
  name: string
  generation: number
  type: 'target' | 'male' | 'female'
  sire?: PedigreeNode
  dam?: PedigreeNode
}

interface DirectPedigree {
  germplasmDbId: string
  germplasmName: string
  parents: { germplasmDbId: string; parentType: 'MALE' | 'FEMALE' }[]
  progeny: { germplasmDbId: string }[]
}

// BrAPI serves one generation at a time. Bound traversal and reuse shared ancestors.
export async function recordedPedigree(focal: string, depth: number, signal: AbortSignal) {
  const reads = new Map<string, Promise<DirectPedigree | undefined>>()
  function read(id: string) {
    const cached = reads.get(id)
    if (cached) return cached
    const params = new URLSearchParams({ germplasmDbId: id, includeProgeny: String(id === focal) })
    const pending = platformTransport.get<{ result: { data: DirectPedigree[] } }>(
      '/brapi/v2/pedigree?' + params, { signal },
    ).then(response => response.result.data.find(row => row.germplasmDbId === id))
    reads.set(id, pending)
    return pending
  }
  async function visit(id: string, generation: number, type: PedigreeNode['type']): Promise<PedigreeNode> {
    const row = await read(id)
    if (!row) throw new Error('A linked accession is no longer available. Reload the pedigree.')
    const node: PedigreeNode = { id, name: row.germplasmName, type, generation }
    if (generation + 1 < Math.min(depth, 5)) {
      await Promise.all(row.parents.map(async parent => {
        const male = parent.parentType === 'MALE'
        node[male ? 'sire' : 'dam'] = await visit(parent.germplasmDbId, generation + 1, male ? 'male' : 'female')
      }))
    }
    return node
  }
  const row = await read(focal)
  return row ? { tree: await visit(focal, 0, 'target'), progeny: row.progeny } : null
}
