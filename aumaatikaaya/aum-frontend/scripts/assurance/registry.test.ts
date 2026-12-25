import { afterEach, expect, test } from 'bun:test'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { loadRegistry, sourceSnapshot, workspace } from './registry.ts'
import { registrySchema } from './schema.ts'

const roots: string[] = []
afterEach(async () => {
  await Promise.all(roots.splice(0).map(path => rm(path, { recursive: true, force: true })))
})

test('catalog identities, route claims and references resolve in the real registry', async () => {
  const { registry, identities } = await loadRegistry(workspace)
  expect(identities.size).toBe(registry.modules.length)
  for (const identity of identities.values()) {
    expect(identity.lifecycle).toBeTruthy()
    expect(identity.catalog).toStartWith('../Ambika/ideal-module-catalog/')
  }
})

test('fingerprints follow tracked, untracked and deleted code while ignoring Markdown', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'aum-assurance-test-'))
  roots.push(cwd)
  const git = (...args: string[]) => execFileSync('git', args, { cwd, stdio: 'ignore' })
  git('init', '-q')
  await mkdir(join(cwd, 'src'))
  const file = (name: string, value: string) => writeFile(join(cwd, name), value)
  await file('src/implementation.ts', 'export const count = 1')
  await file('src/notes.md', '# Notes')
  await file('unrelated.ts', 'export const example = 1')
  git('add', '.')
  git('-c', 'user.name=Assurance Test', '-c', 'user.email=assurance@example.test', '-c', 'commit.gpgsign=false', 'commit', '-qm', 'fixture')

  const registry = registrySchema.parse({
    version: 1,
    modules: [{
      id: 'example', baseline: 'Unassessed', summary: 'Example', scope: 'Example', implemented: ['Example'], paths: ['src'],
      criteria: [{ description: 'Exercise the implementation', checks: ['test'] }],
      checks: [{ id: 'test', description: 'Test', category: 'functional', references: ['src/implementation.ts'] }],
    }],
    pages: [],
  })
  const subject = registry.modules[0]
  const snapshot = () => sourceSnapshot(cwd, registry, subject)
  const initial = await snapshot()
  await file('src/notes.md', '# Updated notes')
  await file('unrelated.ts', 'export const example = 2')
  expect(await snapshot()).toEqual(initial)
  await file('src/new.ts', 'export const child = 1')
  expect(await snapshot()).toMatchObject({ dirty: true })
  expect((await snapshot()).fingerprint).not.toBe(initial.fingerprint)
  await rm(join(cwd, 'src/new.ts'))
  await file('src/implementation.ts', 'export const count = 2')
  expect((await snapshot()).fingerprint).not.toBe(initial.fingerprint)
  await rm(join(cwd, 'src/implementation.ts'))
  expect((await snapshot()).fingerprint).not.toBe(initial.fingerprint)
})
