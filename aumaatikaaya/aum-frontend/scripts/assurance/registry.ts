import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lstat, readFile, readdir, readlink } from 'node:fs/promises'
import { readFileSync, realpathSync, statSync } from 'node:fs'
import { resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { assess, constrainPage } from './policy.ts'
import { evidenceSchema, registrySchema } from './schema.ts'
import type { AssuranceManifest, CatalogIdentity, Evidence, Registry, Snapshot, Subject } from './schema.ts'

export const workspace = fileURLToPath(new URL('../../../', import.meta.url))
const directory = 'module-assurance'
const catalog = '../Ambika/ideal-module-catalog'
const sharedInputs = ['aum-frontend/bun.lock', 'aum-frontend/package.json', 'aum-frontend/tsconfig.json']
const pageInputs = [
  'aum-frontend/src/app/App.tsx',
  'aum-frontend/src/app/routing/index.tsx',
  'aum-frontend/src/app/composition/capabilities.ts',
  'aum-frontend/src/app/shell/BijMantraDesktop.tsx',
]
const backendInputs = ['aum-backend/Cargo.toml', 'aum-backend/Cargo.lock']

function git(args: string[], cwd: string) {
  return execFileSync('git', ['--literal-pathspecs', ...args], { cwd, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 })
}

function repoPath(root: string, path: string): string {
  const full = resolve(root, path)
  if (path.startsWith('/') || path.includes('\\') || path.split('/').includes('..') ||
      !full.startsWith(resolve(root) + sep)) throw new Error(`Invalid workspace path: ${path}`)
  return full
}

function existingPath(root: string, path: string): string {
  const full = repoPath(root, path)
  const expected = resolve(realpathSync(root), path)
  if (realpathSync(full) !== expected) throw new Error(`Symbolic links are unsupported in assurance references: ${path}`)
  return full
}

function references(root: string, values: string[], allowDeletedSource = false) {
  for (const ref of values) {
    const path = ref.split('#')[0]
    try {
      existingPath(root, path)
    } catch (error) {
      if (!allowDeletedSource || (error as NodeJS.ErrnoException).code !== 'ENOENT' ||
          !git(['ls-tree', '--name-only', 'HEAD', '--', path], root).trim()) throw error
    }
  }
}

function requireUnique(values: string[], context: string) {
  if (new Set(values).size !== values.length) throw new Error(`Duplicate ${context}`)
}

function catalogDirectoryIndex(catalogRoot: string) {
  const content = readFileSync(existingPath(catalogRoot, 'CLASSIFICATION_INVENTORY.md'), 'utf8')
  const entries = [...content.matchAll(/^\| \d+ \| `[^`]+` \| `[^`]+` \| `([^`]+)` \| `([^`]+)` \|/gm)]
  requireUnique(entries.map(entry => entry[2]), 'catalog IDs')
  return new Map(entries.map(entry => [entry[2], entry[1]]))
}

function field(content: string, label: string): string {
  const value = content.split('\n').find(line => line.startsWith(`- **${label}:** `))
  if (!value) throw new Error(`Missing catalog field ${label}`)
  return value.slice(label.length + 8).trim().split('`').filter(Boolean)[0].trim()
}

function identity(catalogRoot: string, id: string, index: Map<string, string>): CatalogIdentity {
  const relative = index.get(id)
  if (!relative) throw new Error(`Unknown canonical module: ${id}`)
  const ref = `${relative}/MODULE.md`
  const moduleText = readFileSync(existingPath(catalogRoot, ref), 'utf8')
  if (field(moduleText, 'Canonical ID') !== id) throw new Error(`Catalog identity mismatch: ${id}`)
  const domain = relative.split('/')[0]
  const packPath = relative.slice(0, relative.lastIndexOf('/'))
  const packText = readFileSync(existingPath(catalogRoot, `${packPath}/PACK.md`), 'utf8')
  const owner = field(moduleText, 'Parent Pack')
  if (field(packText, 'Canonical Pack ID') !== owner) throw new Error(`Catalog pack mismatch: ${id}`)
  return {
    name: field(moduleText, 'Canonical Name'),
    pack: owner,
    packName: field(packText, 'Canonical Pack Name'),
    domain,
    lifecycle: field(moduleText, 'Lifecycle Status'),
    catalog: `${catalog}/${ref}`,
  }
}

export function moduleDependencies(registry: Registry, subject: Subject): string[] {
  return 'modules' in subject ? subject.modules.filter(module => module.mandatory).map(module => module.id) : subject.dependencies
}

export function sourceSubjects(registry: Registry, subject: Subject, ancestors: string[] = []): Subject[] {
  if (ancestors.includes(subject.id)) throw new Error(`Cyclic assurance dependencies: ${[...ancestors, subject.id].join(' → ')}`)
  return [subject, ...moduleDependencies(registry, subject).flatMap(id => {
    const module = registry.modules.find(record => record.id === id)
    if (!module) throw new Error(`Unregistered mandatory dependency: ${id}`)
    return sourceSubjects(registry, module, [...ancestors, subject.id])
  })]
}

export async function loadRegistry(root = workspace) {
  const registry = registrySchema.parse(JSON.parse(await readFile(existingPath(root, `${directory}/registry.json`), 'utf8')))
  const catalogRoot = resolve(root, catalog)
  const index = catalogDirectoryIndex(catalogRoot)
  const identities = new Map(registry.modules.map(module => [module.id, identity(catalogRoot, module.id, index)]))
  const subjects = [...registry.modules, ...registry.pages]
  requireUnique(subjects.map(subject => subject.id), 'assurance record IDs')
  requireUnique(registry.pages.flatMap(page => page.routes.map(route => route.toLowerCase().replace(/\/$/, '').replace(/:[\w-]+/g, ':param'))), 'page route patterns')
  for (const page of registry.pages) {
    requireUnique(page.modules.map(module => module.id), `${page.id} related modules`)
    for (const module of page.modules) {
      if (!index.has(module.id)) throw new Error(`Unknown related module: ${module.id}`)
    }
    if (!page.modules.some(module => module.mandatory)) throw new Error(`No mandatory page dependencies: ${page.id}`)
  }
  for (const subject of subjects) {
    requireUnique(moduleDependencies(registry, subject), `${subject.id} mandatory dependencies`)
    sourceSubjects(registry, subject)
    requireUnique(subject.checks.map(check => check.id), `${subject.id} check IDs`)
    const checkIds = new Set(subject.checks.map(check => check.id))
    const criterionChecks = new Set(subject.criteria.flatMap(criterion => criterion.checks))
    if (!criterionChecks.size || [...criterionChecks].some(id => !checkIds.has(id)) ||
        [...checkIds].some(id => !criterionChecks.has(id))) throw new Error(`Checks and criteria must reference each other: ${subject.id}`)
    if (subject.inapplicable.functional || subject.checks.some(check => subject.inapplicable[check.category])) {
      throw new Error(`Conflicting verification applicability: ${subject.id}`)
    }
    const latestApproval = subject.certifications.map(cert => Date.parse(cert.approvedAt))
    if (latestApproval.some((at, i) => i > 0 && at <= latestApproval[i - 1])) {
      throw new Error(`Certifications must be in increasing timestamp order: ${subject.id}`)
    }
    for (const cert of subject.certifications) {
      references(root, [cert.review])
      requireUnique(cert.evidence, `${subject.id} certification evidence IDs`)
      if (Date.parse(cert.approvedAt) > Date.now()) throw new Error(`Future certification: ${subject.id}`)
    }
    references(root, [...subject.paths, ...subject.inputs, ...subject.checks.flatMap(check => check.references)], true)
    references(root, [...subject.references, ...subject.history.flatMap(entry => entry.reference ? [entry.reference] : []),
      ...(subject.notes ? [subject.notes] : [])])
    if (subject.notes && (!subject.notes.startsWith(`${directory}/`) || !subject.notes.endsWith('.md'))) {
      throw new Error(`Assurance notes must be Markdown in ${directory}: ${subject.id}`)
    }
    for (const { command } of subject.checks) {
      if (command && !statSync(existingPath(root, command.cwd)).isDirectory()) {
        throw new Error(`Check working directory must be a directory: ${command.cwd}`)
      }
    }
  }
  return { registry, identities }
}

export async function loadEvidence(root = workspace): Promise<Evidence[]> {
  const folder = existingPath(root, `${directory}/evidence`)
  const files = (await readdir(folder)).filter(file => file.endsWith('.json'))
  const evidence = await Promise.all(files.map(async file => {
    const path = existingPath(root, `${directory}/evidence/${file}`)
    const run = evidenceSchema.parse(JSON.parse(await readFile(path, 'utf8')))
    if (file !== `${run.id}.json` || Date.parse(run.startedAt) > Date.parse(run.finishedAt) ||
        Date.parse(run.finishedAt) > Date.now() ||
        ('exitCode' in run && (run.outcome === 'passed') !== (run.exitCode === 0))) {
      throw new Error(`Invalid execution provenance: ${file}`)
    }
    return run
  }))
  return evidence.sort((a, b) =>
    Date.parse(b.finishedAt) - Date.parse(a.finishedAt) || b.id.localeCompare(a.id))
}

function sourceFiles(root: string, paths: string[]) {
  return [...new Set(git(['ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', ...paths], root)
    .split('\0').filter(file => file && !/\.mdx?$/i.test(file)))].sort()
}

function snapshotSubjects(registry: Registry, subject: Subject) {
  return [...new Map(sourceSubjects(registry, subject).map(record => [record.id, record])).values()]
    .sort((a, b) => a.id.localeCompare(b.id))
}

export function verificationPaths(registry: Registry, subject: Subject): string[] {
  const roots = snapshotSubjects(registry, subject).flatMap(record => [
    ...record.paths, ...record.inputs,
    ...record.checks.flatMap(check => check.references.map(ref => ref.split('#')[0]).filter(ref => !/\.mdx?$/i.test(ref))),
  ])
  return [...new Set([
    ...roots,
    ...('routes' in subject ? pageInputs : []),
    ...(roots.some(path => path.startsWith('aum-frontend/')) ? sharedInputs : []),
    ...(roots.some(path => path.startsWith('aum-backend/')) ? backendInputs : []),
  ])]
}

export async function sourceSnapshot(root: string, registry: Registry, subject: Subject): Promise<Snapshot> {
  const revision = git(['rev-parse', 'HEAD'], root).trim()
  const sources = snapshotSubjects(registry, subject)
  const files = sourceFiles(root, verificationPaths(registry, subject))
  if (!files.length) throw new Error(`No source inputs for ${subject.id}`)
  const digest = createHash('sha256')
  digest.update(JSON.stringify({ version: 1, sources: sources.map(record => ({
    id: record.id, scope: record.scope, implemented: record.implemented, paths: record.paths,
    inputs: record.inputs, contracts: record.contracts, criteria: record.criteria,
    checks: record.checks.map(({ references, ...check }) => ({ ...check, references: references.filter(ref => !/\.mdx?(?:#.*)?$/i.test(ref)) })),
    inapplicable: record.inapplicable, dependencies: moduleDependencies(registry, record),
    routes: 'routes' in record ? record.routes : [],
  })) }))
  for (const file of files) {
    const path = repoPath(root, file)
    const hash = await lstat(path).then(async info => {
      if (info.isSymbolicLink()) return `link:${await readlink(path)}`
      if (!info.isFile()) throw new Error(`Unsupported assurance input: ${file}`)
      return createHash('sha256').update(await readFile(path)).digest('hex')
    }).catch((error: NodeJS.ErrnoException) => {
      if (error.code === 'ENOENT') return null
      throw error
    })
    digest.update(JSON.stringify([file, hash]))
  }
  const dirty = Boolean(git(['status', '--porcelain', '-z', '--', ...files], root))
  return { fingerprint: digest.digest('hex'), revision, dirty }
}

function lastImplementationChange(root: string, subject: Subject) {
  const files = sourceFiles(root, subject.paths)
  if (!files.length) return null
  const [revision, timestamp] = git(['log', '-1', '--format=%H%x00%cI', '--', ...files], root).trim().split('\0')
  return timestamp ? { revision, at: new Date(timestamp).toISOString() } : null
}

export async function buildManifest(root = workspace, selected?: string[]): Promise<AssuranceManifest> {
  const [{ registry, identities }, receipts] = await Promise.all([loadRegistry(root), loadEvidence(root)])
  const view = async <T extends Subject>(record: T) => {
    const snapshot = await sourceSnapshot(root, registry, record)
    const evidence = receipts.filter(run => run.subject === record.id)
    return {
      ...record, ...assess(record, snapshot, evidence), snapshot, evidence,
      lastImplementationChange: lastImplementationChange(root, record),
      engineeringNotes: record.notes ? await readFile(existingPath(root, record.notes), 'utf8') : null,
    }
  }
  const pages = registry.pages.filter(page => !selected || selected.includes(page.id))
  const needed = new Set([...(selected ?? []), ...pages.flatMap(page => page.modules.map(module => module.id))])
  const modules = await Promise.all(registry.modules.filter(record => !selected || needed.has(record.id))
    .map(async record => ({ ...await view(record), ...identities.get(record.id)! })))
  const evaluatedPages = await Promise.all(pages.map(async page => {
    const evaluated = await view(page)
    const dependencies = modules.filter(module => page.modules.some(link => link.id === module.id && link.mandatory))
    return { ...evaluated, ...constrainPage(evaluated, dependencies) }
  }))
  return { modules, pages: evaluatedPages }
}
