import { describe, expect, test } from 'bun:test'
import { assess, constrainPage } from './policy.ts'
import { evidenceSchema, registrySchema } from './schema.ts'
import type { Evidence, Snapshot, Subject } from './schema.ts'

const fingerprint = 'f'.repeat(64)
const oldFingerprint = '0'.repeat(64)
const revision = 'a'.repeat(40)
const snapshot: Snapshot = { fingerprint, revision, dirty: false }
const check = { id: 'test', description: 'Exercise the route', category: 'functional' as const, references: ['test.ts'], command: { cwd: 'app', argv: ['bun', 'test'] } }
const reviewTime = '2026-11-23T08:12:00Z'

const receipt = evidenceSchema.parse({
  version: 1, id: '29abb4ab-af2c-4271-9d25-17cf51a3c5af', subject: 'example', check: check.id,
  startedAt: '2026-11-23T08:10:00Z', finishedAt: '2026-11-23T08:11:00Z',
  ...snapshot, fingerprintAfter: fingerprint, command: check.command, exitCode: 0, outcome: 'passed',
})

function record(): Subject {
  return registrySchema.parse({
    version: 1,
    modules: [{
      id: 'example', summary: 'Example', scope: 'Readback', implemented: ['Readback'], paths: ['src'], baseline: 'Alpha',
      criteria: [{ description: 'Exercise the route', checks: [check.id] }], checks: [check],
      inapplicable: {
        integration: 'Pure function', authorization: 'No policy decisions', persistence: 'Pure function',
        regression: 'No additional regression suite in this fixture', frontend: 'No user interface',
        accessibility: 'No user interface', contracts: 'Private function', concurrency: 'No shared state',
        recovery: 'No durable state', performance: 'Bounded scalar operation', scientific: 'Helper only',
      },
      certifications: [{
        maturity: 'Production-ready', approvedAt: reviewTime, approvedBy: 'Reviewer',
        review: 'decisions/review.md', fingerprint, evidence: [receipt.id],
      }],
    }],
    pages: [],
  }).modules[0]
}

describe('assurance policy', () => {
  test('qualifies a reviewed run with current evidence', () => {
    expect(assess(record(), snapshot, [receipt])).toMatchObject({ maturity: 'Production-ready', verification: 'Current' })
  })

  test('keeps a passing but unreviewed record at its baseline', () => {
    expect(assess({ ...record(), certifications: [] }, snapshot, [receipt])).toMatchObject({
      maturity: 'Alpha', verification: 'Current',
    })
  })

  test('denies unsupported maturity claims and missing evidence', () => {
    const subject = record()
    expect(registrySchema.safeParse({ version: 1, modules: [{ ...subject, baseline: 'Beta' }], pages: [] }).success).toBe(false)
    expect(assess(record(), snapshot, [])).toMatchObject({ maturity: 'Alpha', verification: 'Not verified' })
  })

  test('rejects evidence from a changed working tree or an execution spanning a change', () => {
    expect(assess(record(), { ...snapshot, fingerprint: oldFingerprint, dirty: true }, [receipt])).toMatchObject({
      maturity: 'Alpha', verification: 'Stale',
    })
    expect(assess(record(), snapshot, [{ ...receipt, fingerprintAfter: oldFingerprint } as Evidence])).toMatchObject({
      maturity: 'Alpha', verification: 'Stale',
    })
  })

  test('demotes certifications when current mandatory checks fail or are blocked', () => {
    const newer = { ...receipt, finishedAt: '2026-11-23T08:13:00Z' }
    const failure = { ...newer, outcome: 'failed', exitCode: 1 } as Evidence
    const blocked = { ...newer, outcome: 'blocked', reason: 'Test service unavailable' } as Evidence
    const skipped = { ...newer, outcome: 'skipped', reason: 'No rerun requested' } as Evidence
    expect(assess(record(), snapshot, [skipped, failure, receipt])).toMatchObject({ maturity: 'Alpha', verification: 'Failed' })
    expect(assess(record(), snapshot, [blocked, receipt])).toMatchObject({ maturity: 'Alpha', verification: 'Blocked' })
    expect(assess(record(), snapshot, [skipped, receipt]).verification).toBe('Current')
  })

  test('rejects a successful Rust command when the harness reports zero executed tests', () => {
    const command = { ...check.command, requireRustTests: true as const }
    const subject = { ...record(), checks: [{ ...check, command }] }
    const empty = evidenceSchema.parse({ ...receipt, command, testsPassed: 0 })
    expect(assess(subject, snapshot, [empty])).toMatchObject({ maturity: 'Alpha', verification: 'Failed' })
  })

  test('keeps critical defects and missing applicable categories outside certified maturity', () => {
    const subject = record()
    expect(assess({ ...subject, defects: [{ severity: 'critical', description: 'Integrity gap' }] }, snapshot, [receipt]).maturity).toBe('Alpha')
    expect(assess({ ...subject, inapplicable: {} }, snapshot, [receipt]).maturity).toBe('Alpha')
  })

  test('a page needs current evidence and sufficient maturity for every mandatory module', () => {
    const page = { maturity: 'Production-ready', verification: 'Current', certification: record().certifications[0], promotionGaps: [] } satisfies Parameters<typeof constrainPage>[0]
    expect(constrainPage(page, [{ name: 'Failed storage', maturity: 'Production-ready', verification: 'Failed' }]))
      .toMatchObject({ maturity: 'Alpha', verification: 'Failed' })
    expect(constrainPage(page, [{ name: 'Unassessed storage', maturity: 'Unassessed', verification: 'Current' }]))
      .toMatchObject({ maturity: 'Unassessed' })
    expect(constrainPage(page, [{ name: 'Storage', maturity: 'Beta', verification: 'Current' }]))
      .toMatchObject({ maturity: 'Beta', verification: 'Current' })
  })
})
