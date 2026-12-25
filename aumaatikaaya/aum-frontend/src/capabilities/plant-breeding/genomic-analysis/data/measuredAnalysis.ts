import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'
import { genotypeDatasets } from './genotype-datasets'

const finite = z.number().finite()
const population = z.object({
  metrics: z.object({ shannon_index: finite, observed_heterozygosity: finite, expected_heterozygosity: finite, effective_alleles: finite }),
  distances: z.array(finite),
  fst: finite.nullable(),
  pca: z.object({ scores: z.array(z.tuple([finite, finite])), variance: z.tuple([finite, finite]) }).nullable(),
})
const reml = z.object({ var_a: finite.nonnegative(), var_e: finite.positive(), iterations: z.number().int() })

function rows(text: string) {
  const values = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n').map(line => line.split('\t').map(cell => cell.trim()))
  if (values.some(row => row.some(cell => !cell) || row.length !== values[0].length)) {
    throw new Error('Use a tab between columns. Check for empty cells and unequal row lengths.')
  }
  return values
}

export function parseDosage(text: string) {
  const [header, ...data] = rows(text)
  const grouped = header[1]?.toLowerCase() === 'population'
  const start = grouped ? 2 : 1
  if (header[0]?.toLowerCase() !== 'sample' || new Set(header).size !== header.length ||
      header.length - start < 2 || header.length - start > 128 || data.length < 3 || data.length > 128) {
    throw new Error('Use a sample header, 2–128 distinct marker columns and 3–128 sample rows.')
  }
  const names = data.map(row => row[0])
  if (new Set(names).size !== names.length) throw new Error('Sample identifiers must be unique.')
  const labels = grouped ? [...new Set(data.map(row => row[1]))] : []
  if (labels.length === 1) throw new Error('For differentiation supply at least two populations, or omit the population column.')
  const dosages = data.map(row => row.slice(start).map(cell => {
    if (!/^[012]$/.test(cell)) throw new Error('Each diploid dosage must be 0, 1 or 2. Missing values cannot be imputed here.')
    return Number(cell)
  }))
  return { names, dosages, groups: grouped ? data.map(row => labels.indexOf(row[1])) : undefined }
}

export async function savedMatrix(id: string) {
  const { result } = await genotypeDatasets.matrix(id, 0, 0, 100)
  const matrix = result.dataMatrices.find(item => item.dataMatrixAbbreviation === 'GT')?.dataMatrix
  if (!matrix || result.variantSetDbIds.length !== 1 || result.variantSetDbIds[0] !== id ||
      result.pagination.length !== 2 || result.pagination.some(axis => axis.totalPages !== 1) ||
      result.variantDbIds.length !== matrix.length || matrix.some(row => row.length !== result.callSetDbIds.length)) {
    throw new Error('Select a complete matrix with at most 100 samples and 100 variants. Partial pages cannot be analysed.')
  }
  const dosages = result.callSetDbIds.map((_, sample) => matrix.map(row => {
    const gt = row[sample]
    if (!/^[01][/|][01]$/.test(gt)) throw new Error('Only complete diploid biallelic calls can be analysed. Check the allele matrix for missing calls.')
    return Number(gt[0]) + Number(gt[2])
  }))
  return { names: result.callSetDbIds, dosages, groups: undefined }
}

export async function analysePopulation(text: string, dataset: string) {
  const { names, dosages, groups } = dataset ? await savedMatrix(dataset) : parseDosage(text)
  if (names.length < 3 || dosages[0].length < 2) throw new Error('At least three samples and two markers are required.')
  const result = population.parse(await platformTransport.post('/api/v2/compute/population', { dosages, groups }))
  if (result.distances.length !== names.length ** 2 || (result.pca && result.pca.scores.length !== names.length)) {
    throw new Error('Result dimensions differ from the input. No results displayed.')
  }
  return { ...result, names, count: dosages[0].length, dataset }
}

export function mixedInput(text: string) {
  const [header, ...data] = rows(text)
  if (header.join(',').toLowerCase() !== 'genotype,value' || data.length < 4 || data.length > 100) {
    throw new Error('Supply genotype and value columns with 4–100 observations.')
  }
  const ids = [...new Set(data.map(row => row[0]))]
  if (ids.length < 2 || ids.some(id => data.filter(row => row[0] === id).length < 2)) {
    throw new Error('Supply at least two genotypes, each with at least two observations.')
  }
  const y = data.map(([, value]) => {
    if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value) || !Number.isFinite(Number(value))) {
      throw new Error('Each observation must have a finite numeric value.')
    }
    return Number(value)
  })
  return { y, x: data.map(() => [1]), z: data.map(([id]) => ids.map(label => Number(id === label))),
    a: ids.map(id => ids.map(label => Number(id === label))) }
}

export async function estimateVariance(text: string) {
  const input = mixedInput(text)
  const result = reml.parse(await platformTransport.post('/api/v2/compute/mixed-model', input))
  return { ...result, observations: input.y.length, genotypes: input.a.length }
}
