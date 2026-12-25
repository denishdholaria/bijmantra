import type { ReactNode } from 'react'
import { Link } from 'react-router-dom'
import ReactMarkdown from 'react-markdown'
import type { ModuleView, PageView } from '../../../scripts/assurance/schema'
import { readinessPath } from './paths'

export const statusBadge = 'inline-block rounded-full border border-shell px-2 py-0.5 font-medium'

export function AssuranceTime({ value }: { value?: string | null }) {
  if (!value) return <>—</>
  return <time dateTime={value}>{value.replace('T', ' ').replace(/\.\d+Z$|Z$/, ' UTC')}</time>
}

export function AssuranceSection({ title, children }: { title: string; children: ReactNode }) {
  return <section className="space-y-1"><h3 className="font-semibold text-shell">{title}</h3>{children}</section>
}

export function RelatedModules({ page, modules }: { page: PageView; modules: ModuleView[] }) {
  return (
    <AssuranceSection title="Related capabilities">
      <ul className="list-disc space-y-1 pl-4">
        {page.modules.map(link => {
          const module = modules.find(item => item.id === link.id)
          return (
            <li key={link.id}>
              {module ? <Link className="underline" to={`${readinessPath}#${module.id}`}>{module.name}</Link> : <code>{link.id}</code>}
              {module && <> · <code>{module.id}</code> · {module.maturity} · {module.verification}</>}
              {link.mandatory && ' · Mandatory'}
            </li>
          )
        })}
      </ul>
    </AssuranceSection>
  )
}

function TextList({ items }: { items: string[] }) {
  return <ul className="list-disc space-y-1 pl-4">{items.map(item => <li key={item}>{item}</li>)}</ul>
}

export function AssuranceDetails({ record }: { record: ModuleView | PageView }) {
  const lastExecution = record.evidence.find(run => 'exitCode' in run)
  const references = [...new Set([
    ...('catalog' in record ? [record.catalog] : []),
    ...record.paths, ...record.inputs, ...record.references, ...(record.notes ? [record.notes] : []),
  ])]
  return (
    <div className="space-y-4 break-words">
      <AssuranceSection title="Functional scope"><p>{record.scope}</p></AssuranceSection>
      <AssuranceSection title="Implemented functionality"><TextList items={record.implemented} /></AssuranceSection>
      {record.contracts.length > 0 && <AssuranceSection title="Public contracts"><TextList items={record.contracts} /></AssuranceSection>}
      <AssuranceSection title="Verification checklist">
        <ul className="list-disc space-y-2 pl-4">
          {record.criteria.map(criterion => (
            <li key={criterion.description}>
              {criterion.description}
              <ul className="space-y-1">
                {criterion.checks.map(id => {
                  const check = record.checks.find(item => item.id === id)!
                  return (
                    <li key={id}>
                      <strong>{record.checkStates[id]}</strong> · {check.category}
                      {check.description !== criterion.description && <> · {check.description}</>}
                      <ul>{check.references.map(ref => <li key={ref}><code>{ref}</code></li>)}</ul>
                    </li>
                  )
                })}
              </ul>
            </li>
          ))}
        </ul>
      </AssuranceSection>
      <AssuranceSection title="Verification evidence">
        <dl className="space-y-1">
          <div><dt className="inline font-medium">Last implementation commit </dt><dd className="inline"><AssuranceTime value={record.lastImplementationChange?.at} /> {record.lastImplementationChange && <code>{record.lastImplementationChange.revision.slice(0, 12)}</code>}</dd></div>
          <div><dt className="inline font-medium">Last verification execution </dt><dd className="inline"><AssuranceTime value={lastExecution?.finishedAt} /></dd></div>
          <div><dt className="inline font-medium">Source fingerprint </dt><dd className="inline"><code>{record.snapshot.fingerprint}</code>{record.snapshot.dirty && ' · Local source changes'}</dd></div>
          <div>
            <dt className="inline font-medium">Last maturity certification </dt>
            <dd className="inline">
              {record.certification ? <>
                {record.certification.maturity} · {record.certification.approvedBy} · <AssuranceTime value={record.certification.approvedAt} />
                {' · '}<code>{record.certification.review}</code>
              </> : '—'}
            </dd>
          </div>
        </dl>
        {record.evidence.length ? (
          <ul className="list-disc space-y-2 pl-4">
            {record.evidence.map(run => (
              <li key={run.id}>
                <strong>{run.check} · {run.outcome}</strong> · <AssuranceTime value={run.finishedAt} /> · <code>{run.revision.slice(0, 12)}</code>
                {run.fingerprint !== record.snapshot.fingerprint && ' · Earlier fingerprint'}
                {'fingerprintAfter' in run && (run.fingerprintAfter === null ? ' · Final input fingerprint unavailable'
                  : run.fingerprint !== run.fingerprintAfter && ' · Input changed during execution')}
                {'reason' in run && <p>{run.reason}</p>}
                {'command' in run && <p><code>{run.command.argv.join(' ')}</code> · Exit {run.exitCode}</p>}
                <code>module-assurance/evidence/{run.id}.json</code>
              </li>
            ))}
          </ul>
        ) : <p>No verification receipts recorded.</p>}
      </AssuranceSection>
      {record.limitations.length > 0 && <AssuranceSection title="Known limitations"><TextList items={record.limitations} /></AssuranceSection>}
      {(record.defects.length > 0 || record.promotionGaps.length > 0) && (
        <AssuranceSection title="Outstanding work">
          <TextList items={[...record.defects.map(defect => `${defect.severity} · ${defect.description}`), ...record.promotionGaps]} />
        </AssuranceSection>
      )}
      {record.history.length > 0 && (
        <AssuranceSection title="Engineering history">
          <ul className="list-disc space-y-1 pl-4">
            {[...record.history].sort((a, b) => Date.parse(b.at) - Date.parse(a.at)).map(entry => (
              <li key={`${entry.at}-${entry.summary}`}>
                <AssuranceTime value={entry.at} /> · {entry.author} · {entry.summary}
                {entry.reference && <> · <code>{entry.reference}</code></>}
              </li>
            ))}
          </ul>
        </AssuranceSection>
      )}
      {record.engineeringNotes && (
        <div className="[&_h2]:mb-1 [&_h2]:font-semibold [&_p]:mb-2">
          <ReactMarkdown skipHtml allowedElements={['h2', 'h3', 'p', 'ul', 'ol', 'li', 'em', 'strong', 'code', 'pre', 'blockquote']} unwrapDisallowed>
            {record.engineeringNotes}
          </ReactMarkdown>
        </div>
      )}
      <AssuranceSection title="Source and documentation references">
        <ul className="space-y-1">{references.map(ref => <li key={ref}><code>{ref}</code></li>)}</ul>
      </AssuranceSection>
    </div>
  )
}
