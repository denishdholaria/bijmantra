import { useState, type FormEvent } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { genotypeDatasets, type VcfSubmission } from '../../data/genotype-datasets'

export function VcfDatasetImport({ saved }: { saved: (id: string) => void }) {
  const [file, setFile] = useState<{ text: string; labels: string[] }>()
  const references = useQuery({
    queryKey: ['genotype-import-references'],
    queryFn: ({ signal }) => genotypeDatasets.references(signal),
  })
  const samples = useQuery({
    queryKey: ['genotype-import-samples'],
    queryFn: ({ signal }) => genotypeDatasets.samples(signal),
  })
  const readFile = useMutation({
    mutationFn: async (selected: File) => {
      if (selected.size > 1024 * 1024) throw new Error('Choose an uncompressed VCF of at most 1 MiB.')
      const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await selected.arrayBuffer())
      const header = text.split(/\r?\n/).find(line => line.startsWith('#CHROM\t'))
      const labels = header?.split('\t').slice(9) ?? []
      if (labels.length < 1 || labels.length > 128 || labels.some(label => !label) || new Set(labels).size !== labels.length) {
        throw new Error('The VCF header must contain 1 to 128 distinct sample labels.')
      }
      return { text, labels }
    },
    onSuccess: setFile,
  })
  const preview = useMutation({
    mutationFn: async (submission: VcfSubmission) => ({
      submission,
      result: await genotypeDatasets.previewVcf(submission),
    }),
  })
  const commit = useMutation({
    mutationFn: ({ submission, result }: NonNullable<typeof preview.data>) =>
      genotypeDatasets.importVcf(submission, result.manifest_sha256),
    onSuccess: result => saved(result.variant_set_id),
  })
  const pending = preview.isPending || commit.isPending || readFile.isPending
  const result = preview.data?.result
  const failure = commit.error ?? preview.error ?? readFile.error ?? references.error

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!file || pending) return
    const values = new FormData(event.currentTarget)
    preview.mutate({
      request_id: crypto.randomUUID(),
      name: String(values.get('name')).trim(),
      reference_set_id: String(values.get('reference')),
      sample_ids: Object.fromEntries(file.labels.map((label, index) => [
        label, String(values.get(`sample-${index}`)).trim(),
      ])),
      vcf: file.text,
    })
  }

  return <form className="space-y-4" onSubmit={submit} onChange={() => {
    preview.reset()
    commit.reset()
  }}>
    <fieldset className="space-y-4" disabled={pending}>
      <div className="space-y-1">
        <Label htmlFor="vcf-name">Dataset name</Label>
        <Input id="vcf-name" name="name" maxLength={160} required />
      </div>
      <div className="space-y-1">
        <Label htmlFor="vcf-reference">Reference assembly</Label>
        <select id="vcf-reference" name="reference" required className="h-9 w-full rounded-md border border-input bg-background px-3 text-sm">
          <option value="">{references.isPending ? 'Loading assemblies…' : 'Choose a versioned assembly'}</option>
          {references.data?.result.data.filter(reference => reference.assemblyPUI).map(reference =>
            <option key={reference.referenceSetDbId} value={reference.referenceSetDbId}>{reference.referenceSetName} · {reference.assemblyPUI}</option>,
          )}
        </select>
      </div>
      <div className="space-y-1">
        <Label htmlFor="vcf-file">VCF file</Label>
        <Input id="vcf-file" type="file" accept=".vcf" required onChange={event => {
          const chosen = event.target.files?.[0]
          setFile(undefined)
          readFile.reset()
          if (chosen) readFile.mutate(chosen)
        }} />
      </div>
      {file && <fieldset className="space-y-2 rounded-md border p-3">
        <legend className="px-1 text-sm font-medium">Match VCF samples to registered sample IDs</legend>
        <datalist id="vcf-available-samples">
          {samples.data?.result.data.map(sample => <option key={sample.sampleDbId} value={sample.sampleDbId} label={sample.sampleName} />)}
        </datalist>
        {file.labels.map((label, index) => <div key={label} className="space-y-1">
          <Label htmlFor={`vcf-sample-${index}`}>Sample ID for {label}</Label>
          <Input id={`vcf-sample-${index}`} name={`sample-${index}`} list="vcf-available-samples" required />
        </div>)}
      </fieldset>}
      <Button type="submit" variant="outline" disabled={!file || !!result}>Preview VCF</Button>
    </fieldset>
    {failure && <p role="alert" className="text-sm text-destructive">{failure.message}</p>}
    {result && <div className="space-y-2">
      <p role="status" className="text-sm">
        {result.variant_count} variants · {result.sample_count} samples · {result.call_count} calls · {result.missing_count} missing
      </p>
      <dl className="space-y-2 text-sm">
        <div><dt className="font-medium">Reference assembly</dt><dd className="break-all">{result.assembly_pui}</dd></div>
        <div><dt className="font-medium">Source file SHA-256</dt><dd className="break-all font-mono text-xs">{result.source.sha256}</dd></div>
      </dl>
      {result.sample_mapping && <table aria-label="Resolved sample mapping" className="w-full text-left text-sm">
        <thead className="border-b"><tr>
          <th scope="col" className="p-2">VCF label</th>
          <th scope="col" className="p-2">Registered sample</th>
          <th scope="col" className="p-2">Linked accession ID</th>
        </tr></thead>
        <tbody>
          {result.sample_mapping.map(sample => <tr key={sample.label} className="border-b last:border-0">
            <th scope="row" className="break-all p-2 font-medium">{sample.label}</th>
            <td className="p-2">
              <span className="block break-all">{sample.sample_name}</span>
              <span className="block break-all font-mono text-xs text-muted-foreground">{sample.sample_id}</span>
            </td>
            <td className="break-all p-2 font-mono text-xs">{sample.accession_id ?? 'No accession linked'}</td>
          </tr>)}
        </tbody>
      </table>}
      <Button type="button" disabled={pending} onClick={() => {
        if (preview.data) commit.mutate(preview.data)
      }}>Import VCF</Button>
    </div>}
  </form>
}
