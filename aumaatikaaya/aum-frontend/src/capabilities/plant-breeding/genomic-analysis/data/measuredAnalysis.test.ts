import { describe, expect, it, vi } from 'vitest'
import { genotypeDatasets } from './genotype-datasets'
import { mixedInput, parseDosage, savedMatrix } from './measuredAnalysis'

vi.mock('./genotype-datasets', () => ({ genotypeDatasets: { matrix: vi.fn() } }))
vi.mock('@/platform/auth/transport', () => ({ platformTransport: {} }))

describe('measured data only', () => {
  it('preserves identifiers and zero dosages', () => {
    expect(parseDosage('sample\tpopulation\tX\tY\n01\ta\t0\t0\n02\ta\t1\t0\n03\tb\t2\t1')).toEqual({
      names: ['01','02','03'], dosages: [[0,0],[1,0],[2,1]], groups: [0,0,1],
    })
  })
  it.each(['A\t2\t0','C\t\t1','C\t-1\t2','C\t2\t1\t0'])('refuses duplicate labels and invalid dosages %s', invalid => {
    expect(() => parseDosage('sample\tX\tY\nA\t0\t0\nB\t1\t1\n' + invalid)).toThrow()
  })
  it('uses the observed order and genotype incidence for REML', () => {
    expect(mixedInput('genotype\tvalue\nG\t0\nH\t1\nG\t2\nH\t3')).toEqual({
      y: [0,1,2,3], x: [[1],[1],[1],[1]], z: [[1,0],[0,1],[1,0],[0,1]], a: [[1,0],[0,1]],
    })
    expect(() => mixedInput('genotype\tvalue\nG\t1\nH\t1\nH\t2\nH\t3')).toThrow()
  })
  it('transposes BrAPI variant rows and refuses partial or missing genotype calls', async () => {
    const result = {
      variantSetDbIds: ['set'], callSetDbIds: ['A','B','C'], variantDbIds: ['X','Y'], unknownString: '.',
      dataMatrices: [{ dataMatrixAbbreviation: 'GT', dataMatrix: [['0/0','1|0','1/1'],['0/1','0/0','0|0']] }],
      pagination: (['VARIANTS','CALLSETS'] as const).map(dimension => ({ dimension, page: 0, pageSize: 100, totalPages: 1 })),
    }
    vi.mocked(genotypeDatasets.matrix).mockResolvedValue({ result })
    expect((await savedMatrix('set')).dosages).toEqual([[0,1],[1,0],[2,0]])
    result.pagination[0].totalPages = 2
    await expect(savedMatrix('set')).rejects.toThrow(/Partial/)
    result.pagination[0].totalPages = 1
    result.dataMatrices[0].dataMatrix[0][0] = '.'
    await expect(savedMatrix('set')).rejects.toThrow(/missing/)
  })
})
