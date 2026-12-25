import { z } from 'zod'

const uuid = z.string().uuid()
const bases = z.string().regex(/^[ACGTN]{1,512}$/)
const axis = z.object({
  dimension: z.enum(['VARIANTS', 'CALLSETS']),
  page: z.number().int().nonnegative(),
  pageSize: z.number().int().positive(),
  totalCount: z.number().int().positive(),
  totalPages: z.number().int().positive(),
})

const response = z.object({
  dataset: z.object({
    variantSetDbId: uuid, variantSetName: z.string().min(1), referenceSetDbId: uuid,
    variantCount: z.number().int().positive().max(1000), callSetCount: z.number().int().positive().max(128),
    additionalInfo: z.object({ assemblyPUI: z.string().min(1), manifestSHA256: z.string().regex(/^[a-f0-9]{64}$/) }),
  }),
  variants: z.array(z.object({
    variantDbId: uuid, variantSetDbIds: z.tuple([uuid]), variantNames: z.array(z.string().min(1)).min(1),
    referenceSetDbId: uuid, referenceDbId: uuid, referenceName: z.string().optional(),
    start: z.number().int().nonnegative(), end: z.number().int().positive(),
    referenceBases: bases, alternateBases: z.array(bases).min(1).max(64),
  })).max(1000),
  samples: z.array(z.object({
    callSetDbId: uuid, sampleDbId: uuid, callSetName: z.string().min(1), variantSetDbIds: z.tuple([uuid]),
  })).max(128),
  matrix: z.object({
    variantSetDbIds: z.tuple([uuid]), variantDbIds: z.array(uuid), callSetDbIds: z.array(uuid),
    pagination: z.array(axis).length(2),
    sepPhased: z.literal('|'), sepUnphased: z.literal('/'), unknownString: z.literal('.'),
    dataMatrices: z.tuple([z.object({
      dataMatrixAbbreviation: z.literal('GT'), dataMatrix: z.array(z.array(z.string().min(1).max(47))),
    })]),
  }),
})

function validCall(value: string, alternatives: number) {
  const tokens = value.split(value.includes('|') ? '|' : '/')
  return tokens.length <= 16 && tokens.every(token =>
    token === '.' || (/^(0|[1-9][0-9]?)$/.test(token) && Number(token) <= alternatives))
}

function unique(values: string[]) {
  return new Set(values).size === values.length
}

// This profile supplies the two complete catalog axes in dataset order.
// Cross-check each requested slice before attaching any labels to a GT cell.
export function matrixPage(input: unknown, id: string, variantPage: number, callSetPage: number, size: number) {
  const parsed = response.safeParse(input)
  if (!parsed.success) return null
  const { dataset, variants, samples, matrix } = parsed.data
  if (dataset.variantSetDbId !== id || matrix.variantSetDbIds[0] !== id ||
      variants.length !== dataset.variantCount || samples.length !== dataset.callSetCount ||
      !unique(variants.map(v => v.variantDbId)) || !unique(samples.map(s => s.callSetDbId)) ||
      !unique(samples.map(s => s.sampleDbId)) || !unique(samples.map(s => s.callSetName)) ||
      !unique(variants.map(v => v.variantNames[0])) ||
      variants.some(v => v.variantSetDbIds[0] !== id || v.referenceSetDbId !== dataset.referenceSetDbId ||
        v.end - v.start !== v.referenceBases.length || !unique([v.referenceBases, ...v.alternateBases])) ||
      samples.some(s => s.variantSetDbIds[0] !== id)) return null

  function matches(dimension: 'VARIANTS' | 'CALLSETS', page: number, total: number) {
    const info = matrix.pagination.find(entry => entry.dimension === dimension)
    return info && info.page === page && info.pageSize === size && info.totalCount === total &&
      info.totalPages === Math.ceil(total / size) && page < info.totalPages
  }
  if (!matches('VARIANTS', variantPage, variants.length) || !matches('CALLSETS', callSetPage, samples.length)) return null
  const rows = variants.slice(variantPage * size, (variantPage + 1) * size)
  const columns = samples.slice(callSetPage * size, (callSetPage + 1) * size)
  const cells = matrix.dataMatrices[0].dataMatrix
  if (rows.length !== matrix.variantDbIds.length || columns.length !== matrix.callSetDbIds.length ||
      rows.some((row, i) => row.variantDbId !== matrix.variantDbIds[i]) ||
      columns.some((column, i) => column.callSetDbId !== matrix.callSetDbIds[i]) ||
      cells.length !== rows.length || cells.some((row, i) => row.length !== columns.length ||
        row.some(call => !validCall(call, rows[i].alternateBases.length)))) return null

  return { dataset, variants: rows, samples: columns, matrix, variantInterval: 'zero-based, half-open' }
}
