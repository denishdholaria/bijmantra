import { z } from 'zod'

const label = z.string().trim().min(1)
const key = z.string().regex(/^[a-z0-9][a-z0-9_.-]*$/)
const timestamp = z.iso.datetime()
const digest = z.string().regex(/^[a-f0-9]{64}$/)
const revision = z.string().regex(/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/)
const paths = z.array(label)
const category = z.enum([
  'functional', 'frontend', 'accessibility', 'contracts', 'authorization',
  'persistence', 'concurrency', 'integration', 'recovery', 'performance',
  'scientific', 'regression',
])

const check = z.strictObject({
  id: key,
  description: label,
  category,
  references: paths.min(1),
  command: z.strictObject({ cwd: label, argv: z.array(label).min(1), requireRustTests: z.literal(true).optional() }).optional(),
})

const certification = z.strictObject({
  maturity: z.enum(['Beta', 'Production-ready']),
  approvedBy: label,
  approvedAt: timestamp,
  review: label,
  fingerprint: digest,
  evidence: z.array(z.uuid()).min(1),
})

const subject = {
  id: key,
  summary: label,
  scope: label,
  implemented: z.array(label).min(1),
  paths: paths.min(1),
  inputs: paths.default([]),
  contracts: z.array(label).default([]),
  baseline: z.enum(['Unassessed', 'Preview', 'Alpha']),
  criteria: z.array(z.strictObject({ description: label, checks: z.array(key).min(1) })).min(1),
  checks: z.array(check).min(1),
  inapplicable: z.partialRecord(category, label).default({}),
  limitations: z.array(label).default([]),
  defects: z.array(z.strictObject({ description: label, severity: z.enum(['critical', 'major', 'minor']) })).default([]),
  references: paths.default([]),
  notes: label.optional(),
  history: z.array(z.strictObject({
    at: timestamp,
    author: label,
    summary: label,
    reference: label.optional(),
  })).default([]),
  certifications: z.array(certification).default([]),
}

export const registrySchema = z.strictObject({
  version: z.literal(1),
  modules: z.array(z.strictObject({ ...subject, dependencies: z.array(key).default([]) })),
  pages: z.array(z.strictObject({
    ...subject,
    name: label,
    routes: z.array(z.string().regex(/^\/[^?#*]*$/)).min(1),
    modules: z.array(z.strictObject({ id: key, mandatory: z.boolean() })).min(1),
  })),
})

const receipt = {
  version: z.literal(1),
  id: z.uuid(),
  subject: key,
  check: key,
  startedAt: timestamp,
  finishedAt: timestamp,
  revision,
  fingerprint: digest,
  dirty: z.boolean(),
  runtime: z.strictObject({ platform: label, bun: label.optional(), node: label.optional(), cargo: label.optional() }).optional(),
}

export const evidenceSchema = z.discriminatedUnion('outcome', [
  z.strictObject({
    ...receipt,
    outcome: z.enum(['passed', 'failed']),
    command: check.shape.command.unwrap(),
    exitCode: z.number().int().nonnegative(),
    testsPassed: z.number().int().nonnegative().optional(),
    fingerprintAfter: digest.nullable(),
  }),
  z.strictObject({ ...receipt, outcome: z.enum(['blocked', 'skipped']), reason: label }),
])

export type Registry = z.infer<typeof registrySchema>
export type Evidence = z.infer<typeof evidenceSchema>
export type Check = z.infer<typeof check>
export type Subject = Registry['modules'][number] | Registry['pages'][number]
export type Maturity = Subject['baseline'] | Subject['certifications'][number]['maturity']
export type Verification = 'Not verified' | 'Current' | 'Stale' | 'Failed' | 'Blocked'
export type CatalogIdentity = { name: string; pack: string; packName: string; domain: string; lifecycle: string; catalog: string }
export type Snapshot = { fingerprint: string; revision: string; dirty: boolean }
export type SubjectView = {
  maturity: Maturity
  verification: Verification
  lastVerifiedAt: string | null
  lastImplementationChange: { at: string; revision: string } | null
  snapshot: Snapshot
  certification: Subject['certifications'][number] | null
  promotionGaps: string[]
  evidence: Evidence[]
  checkStates: Record<string, Verification>
  engineeringNotes: string | null
}
export type ModuleView = Registry['modules'][number] & CatalogIdentity & SubjectView
export type PageView = Registry['pages'][number] & SubjectView
export type AssuranceManifest = { modules: ModuleView[]; pages: PageView[] }
