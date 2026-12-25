import { spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { link, unlink, writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { buildManifest, loadEvidence, loadRegistry, sourceSnapshot, verificationPaths, workspace } from './registry.ts'
import { evidenceSchema } from './schema.ts'
import type { Evidence } from './schema.ts'

async function append(run: Evidence) {
  const path = resolve(workspace, 'module-assurance/evidence', `${run.id}.json`)
  const temporary = `${path}.tmp`
  await writeFile(temporary, JSON.stringify(evidenceSchema.parse(run), null, 2) + '\n', { flag: 'wx' })
  try {
    await link(temporary, path)
  } finally {
    await unlink(temporary)
  }
  console.log(`${run.outcome}: module-assurance/evidence/${run.id}.json`)
}

function toolVersion(executable: string) {
  const version = spawnSync(executable, ['--version'], { encoding: 'utf8', timeout: 5000 })
  return version.status === 0 ? version.stdout.trim() : undefined
}

async function main([action, target, checkId, status, ...words]: string[]) {
  const { registry } = await loadRegistry()
  const subjects = [...registry.modules, ...registry.pages]
  if (action === 'validate') {
    const manifest = await buildManifest()
    console.log(`Validated ${manifest.modules.length} module and ${manifest.pages.length} page records.`)
    return
  }
  if (action === 'list' || action === 'show' || action === 'affected') {
    if (action !== 'list' && !target) throw new Error('Supply a module ID, page ID, route pattern or source path.')
    const ids = action === 'list' ? undefined : subjects.filter(record =>
      action === 'show'
        ? record.id === target || ('routes' in record && record.routes.includes(target))
        : verificationPaths(registry, record)
          .some(path => target === path || target.startsWith(`${path}/`) || path.startsWith(`${target}/`)),
    ).map(record => record.id)
    if (ids && !ids.length) throw new Error(`No assurance record maps to ${target}.`)
    const manifest = await buildManifest(workspace, ids)
    if (action === 'show') console.log(JSON.stringify(manifest, null, 2))
    else for (const record of [...manifest.modules, ...manifest.pages]) {
      console.log(`${record.id}\t${record.maturity}\t${record.verification}`)
    }
    return
  }
  if (action !== 'run' && action !== 'mark') {
    throw new Error('Use validate, list, show <id|route-pattern>, affected <path>, run <id> <check>, or mark <id> <check> <blocked|skipped> <reason>.')
  }
  await loadEvidence()
  const record = subjects.find(subject => subject.id === target)
  const check = record?.checks.find(check => check.id === checkId)
  if (!record || !check) throw new Error('Unknown record or check ID.')
  const source = await sourceSnapshot(workspace, registry, record)
  const receipt = {
    version: 1 as const,
    id: randomUUID(),
    subject: record.id,
    check: check.id,
    ...source,
    runtime: {
      platform: `${process.platform}/${process.arch}`,
      bun: process.versions.bun,
      node: !check.command?.requireRustTests ? toolVersion('node') : undefined,
      cargo: check.command?.requireRustTests ? toolVersion('cargo') : undefined,
    },
  }
  if (action === 'mark') {
    if ((status !== 'blocked' && status !== 'skipped') || !words.length) throw new Error('Supply blocked or skipped and a reason.')
    await append({ ...receipt, outcome: status, startedAt: new Date().toISOString(), finishedAt: new Date().toISOString(), reason: words.join(' ') })
    return
  }
  if (status) throw new Error('Run accepts a record ID and check ID only.')
  if (!check.command) throw new Error('This check has no configured execution. See its references or record it as blocked or skipped.')
  const [executable, ...args] = check.command.argv
  const startedAt = new Date().toISOString()
  const result = spawnSync(executable, args, {
    cwd: resolve(workspace, check.command.cwd),
    stdio: ['inherit', check.command.requireRustTests ? 'pipe' : 'inherit', 'inherit'],
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  })
  const finishedAt = new Date().toISOString()
  const testsPassed = typeof result.stdout !== 'string' ? undefined : [...result.stdout.matchAll(/^test result: [^.]+\. (\d+) passed;/gm)]
    .reduce((total, match) => total + Number(match[1]), 0)
  if (result.stdout) process.stdout.write(result.stdout)
  if (result.status === null) {
    await append({ ...receipt, outcome: 'blocked', startedAt, finishedAt, reason: (result.error as NodeJS.ErrnoException | undefined)?.code ?? result.signal ?? 'No exit status' })
    process.exitCode = 1
    return
  }
  if (check.command.requireRustTests && result.status === 0 && !testsPassed) {
    await append({ ...receipt, outcome: 'blocked', startedAt, finishedAt, reason: 'The test harness exited successfully but reported zero passing tests.' })
    process.exitCode = 1
    return
  }
  let fingerprintAfter: string | null = null
  try {
    const { registry } = await loadRegistry()
    const current = [...registry.modules, ...registry.pages].find(subject => subject.id === record.id)
    if (current) fingerprintAfter = (await sourceSnapshot(workspace, registry, current)).fingerprint
  } catch (error) {
    console.error(`Unable to fingerprint the completed run: ${String(error)}`)
  }
  await append({
    ...receipt, startedAt, finishedAt, command: check.command, outcome: result.status === 0 ? 'passed' : 'failed',
    exitCode: result.status, testsPassed, fingerprintAfter,
  })
  if (source.fingerprint !== fingerprintAfter) {
    console.error('Source or verification policy changed during execution. The receipt cannot verify the current source.')
    process.exitCode = 1
  } else process.exitCode = result.status
}

main(process.argv.slice(2)).catch(error => {
  console.error(error instanceof Error ? error.message : String(error))
  process.exitCode = 1
})
