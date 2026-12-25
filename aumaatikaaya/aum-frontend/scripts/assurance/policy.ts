import type { Check, Evidence, Maturity, ModuleView, PageView, Snapshot, Subject, Verification } from './schema.ts'

export const maturityOrder: Maturity[] = ['Unassessed', 'Preview', 'Alpha', 'Beta', 'Production-ready']
const betaCategories = ['functional', 'integration', 'authorization', 'persistence', 'regression'] as const
const productionCategories = [
  ...betaCategories, 'frontend', 'accessibility', 'contracts', 'concurrency',
  'recovery', 'performance', 'scientific',
] as const

export function commandMatches(evidence: Evidence, check: Check): boolean {
  if (!('command' in evidence) || !check.command) return false
  return evidence.command.cwd === check.command.cwd &&
    evidence.command.requireRustTests === check.command.requireRustTests &&
    JSON.stringify(evidence.command.argv) === JSON.stringify(check.command.argv)
}

export function assess(subject: Subject, snapshot: Snapshot, history: Evidence[]) {
  const latest = new Map<string, Evidence>()
  for (const run of history) {
    if (run.outcome !== 'skipped' && !latest.has(run.check)) latest.set(run.check, run)
  }

  const checkStates: Record<string, Verification> = Object.fromEntries(subject.checks.map(check => {
    const run = latest.get(check.id)
    if (!run) return [check.id, 'Not verified']
    if (run.fingerprint !== snapshot.fingerprint) return [check.id, 'Stale']
    if (run.outcome === 'blocked') return [check.id, 'Blocked']
    if (run.outcome === 'skipped' || !commandMatches(run, check) ||
        !('fingerprintAfter' in run) || run.fingerprintAfter !== snapshot.fingerprint) {
      return [check.id, 'Stale']
    }
    return [check.id, run.outcome === 'passed' && run.exitCode === 0 &&
      (!check.command?.requireRustTests || Boolean(run.testsPassed)) ? 'Current' : 'Failed']
  }))
  const verification = combinedVerification(Object.values(checkStates))
  const approved = subject.certifications.at(-1) ?? null
  const target = approved?.maturity ?? 'Production-ready'
  const categories = target === 'Beta' ? betaCategories : productionCategories
  const promotionGaps: string[] = []
  if (!approved) promotionGaps.push('No maturity certification recorded.')
  if (approved && approved.fingerprint !== snapshot.fingerprint) promotionGaps.push('The certification applies to an earlier source or verification policy.')
  if (verification !== 'Current') promotionGaps.push('Every mandatory check needs current passing evidence.')
  if (subject.defects.some(defect => defect.severity === 'critical')) promotionGaps.push('A critical defect is open.')
  if (target === 'Production-ready' && subject.defects.some(defect => defect.severity === 'major')) {
    promotionGaps.push('A major defect is open.')
  }
  for (const category of categories) {
    if (!subject.checks.some(check => check.category === category) && !subject.inapplicable[category]) {
      promotionGaps.push(`Verification coverage is missing for ${category}.`)
    }
  }
  if (approved) {
    const accepted = history.filter(run => approved.evidence.includes(run.id))
    if (accepted.length !== approved.evidence.length || subject.checks.some(check =>
      !accepted.some(run => run.check === check.id && run.outcome === 'passed' &&
        run.exitCode === 0 && run.fingerprint === approved.fingerprint &&
        run.fingerprintAfter === approved.fingerprint && commandMatches(run, check) &&
        (!check.command?.requireRustTests || Boolean(run.testsPassed)) &&
        Date.parse(run.finishedAt) <= Date.parse(approved.approvedAt)))) {
      promotionGaps.push('The review must cite a qualifying execution for every mandatory check.')
    }
  }
  const lastPass = history.find(run => run.outcome === 'passed' && run.fingerprint === run.fingerprintAfter)
  return {
    maturity: approved && promotionGaps.length === 0 ? approved.maturity : subject.baseline,
    verification,
    lastVerifiedAt: lastPass?.finishedAt ?? null,
    certification: approved,
    promotionGaps,
    checkStates,
  }
}

export function combinedVerification(states: Verification[]): Verification {
  for (const state of ['Failed', 'Blocked', 'Stale', 'Not verified'] as const) {
    if (states.includes(state)) return state
  }
  return states.length ? 'Current' : 'Not verified'
}

export function constrainPage(
  page: Pick<PageView, 'maturity' | 'verification' | 'certification' | 'promotionGaps'>,
  dependencies: Pick<ModuleView, 'name' | 'maturity' | 'verification'>[],
) {
  const verification = combinedVerification([page.verification, ...dependencies.map(module => module.verification)])
  const rank = Math.min(maturityOrder.indexOf(page.maturity), ...dependencies.map(module => maturityOrder.indexOf(module.maturity)))
  const verificationLimit = verification === 'Current' ? maturityOrder.length - 1 : maturityOrder.indexOf('Alpha')
  const target = page.certification?.maturity ?? 'Production-ready'
  const blockers = dependencies
    .filter(module => module.verification !== 'Current' || maturityOrder.indexOf(module.maturity) < maturityOrder.indexOf(target))
    .map(module => `Mandatory module ${module.name} is ${module.maturity} / ${module.verification}.`)
  return {
    maturity: maturityOrder[Math.min(rank, verificationLimit)],
    verification,
    promotionGaps: [...page.promotionGaps, ...blockers],
  }
}
