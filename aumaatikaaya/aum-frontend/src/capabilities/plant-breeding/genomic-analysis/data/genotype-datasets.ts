import { platformTransport } from '@/platform/auth/transport'

interface Collection<T> {
  metadata: { pagination: { currentPage: number; totalPages: number } }
  result: { data: T[] }
}

export interface GenotypeDataset {
  variantSetDbId: string
  variantSetName: string
  referenceSetDbId: string
  callSetCount: number
  variantCount: number
  additionalInfo: { assemblyPUI: string; manifestSHA256: string; callCount: number }
}

interface DatasetSource {
  format: 'VCFv4.2'
  sha256: string
}

export interface VcfSubmission {
  request_id: string
  reference_set_id: string
  name: string
  sample_ids: Record<string, string>
  vcf: string
}

interface VcfPreview {
  assembly_pui: string
  manifest_sha256: string
  sample_count: number
  variant_count: number
  call_count: number
  missing_count: number
  source: DatasetSource
  sample_mapping?: {
    label: string
    sample_id: string
    sample_name: string
    accession_id: string | null
  }[]
}

interface DatasetReceipt {
  variant_set_id: string
  manifest_version: number
  manifest_sha256: string
  assembly_pui: string
  sample_count: number
  call_count: number
  actor: { subject: string; email: string }
  recorded_at_ms: number
  source?: DatasetSource
}

interface MatrixData {
  variantSetDbIds: string[]
  variantDbIds: string[]
  callSetDbIds: string[]
  dataMatrices: { dataMatrixAbbreviation: string; dataMatrix: string[][] }[]
  pagination: { dimension: 'VARIANTS' | 'CALLSETS'; page: number; pageSize: number; totalPages: number }[]
  unknownString: string
}

export const genotypeDatasets = {
  references: (signal: AbortSignal) => platformTransport.get<Collection<{
    referenceSetDbId: string; referenceSetName: string; assemblyPUI?: string
  }>>('/brapi/v2/referencesets?pageSize=1000', { signal }),
  samples: (signal: AbortSignal) => platformTransport.get<Collection<{
    sampleDbId: string; sampleName: string
  }>>('/brapi/v2/samples?pageSize=1000', { signal }),
  previewVcf: (submission: VcfSubmission) =>
    platformTransport.post<VcfPreview>('/api/v2/genotyping/genotype-datasets/vcf/preview?include_sample_mapping=true', submission),
  importVcf: (submission: VcfSubmission, expected_manifest_sha256: string) =>
    platformTransport.post<DatasetReceipt>('/api/v2/genotyping/genotype-datasets/vcf', {
      ...submission, expected_manifest_sha256,
    }),
  list: (page: number, signal?: AbortSignal) => platformTransport.get<Collection<GenotypeDataset>>(
    `/brapi/v2/variantsets?page=${page}&pageSize=50`, { signal },
  ),
  detail: (id: string, signal?: AbortSignal) => platformTransport.get<{ result: GenotypeDataset }>(
    `/brapi/v2/variantsets/${encodeURIComponent(id)}`, { signal },
  ),
  receipt: (id: string, signal?: AbortSignal) => platformTransport.get<DatasetReceipt>(
    `/api/v2/genotyping/genotype-datasets/${encodeURIComponent(id)}`, { signal },
  ),
  matrix: (id: string, variantPage: number, callSetPage: number, size: number, signal?: AbortSignal) => {
    const query = new URLSearchParams({ variantSetDbId: id,
      dimensionVariantPage: String(variantPage), dimensionVariantPageSize: String(size),
      dimensionCallSetPage: String(callSetPage), dimensionCallSetPageSize: String(size) })
    return platformTransport.get<{ result: MatrixData }>(`/brapi/v2/allelematrix?${query}`, { signal })
  },
  variants: (id: string, signal?: AbortSignal) => {
    const query = new URLSearchParams({ variantSetDbId: id, pageSize: '1000' })
    return platformTransport.get<Collection<{ variantDbId: string; variantNames: string[] }>>(`/brapi/v2/variants?${query}`, { signal })
  },
  callSets: (id: string, signal?: AbortSignal) => {
    const query = new URLSearchParams({ variantSetDbId: id, pageSize: '128' })
    return platformTransport.get<Collection<{ callSetDbId: string; callSetName: string; sampleDbId: string }>>(`/brapi/v2/callsets?${query}`, { signal })
  },
}
