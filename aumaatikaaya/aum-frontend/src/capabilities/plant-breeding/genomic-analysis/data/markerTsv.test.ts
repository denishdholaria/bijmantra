import { describe, expect, it } from 'vitest'
import type { CatalogLinkageGroup, CatalogMap, CatalogMarker } from './genomic-maps'
import { markerTsv, supportsMapDetails } from './markerTsv'

const map: CatalogMap = {
  mapDbId: 'm1', mapName: 'Rice', mapPUI: 'urn:rice:map', commonCropName: 'Rice',
  type: 'Physical', unit: 'bp', linkageGroupCount: 1,
  additionalInfo: {
    referenceSetDbId: 'set-1', referenceSetName: 'Rice build', assemblyPUI: 'build.1',
    coordinateOrigin: 1, accessScope: 'organization',
  },
}
const row: CatalogMarker = {
  variantName: 'marker', variantDbId: 'v1', mapDbId: 'm1', mapName: 'Rice', linkageGroupName: 'chr01',
  additionalInfo: { markerPositionDbId: 'p1', coordinate: 1, unit: 'bp', referenceDbId: 'seq-1' },
}

const group: CatalogLinkageGroup = {
  linkageGroupName: 'chr01', additionalInfo: { unit: 'bp', coordinateLimit: 100, referenceDbId: 'seq-1' },
}

describe('marker TSV', () => {
  it('preserves the original seven columns by default', () => {
    expect(markerTsv([row])).toBe('Marker\tVariant ID\tMap\tMap ID\tLinkage group\tPosition\tUnit\nmarker\tv1\tRice\tm1\tchr01\t1\tbp\n')
  })

  it('retains the build and sequence IDs even for identical linkage group names', () => {
    expect(markerTsv([row], map, [group])).toContain('p1\turn:rice:map\tPhysical\t1\tset-1\tRice build\tbuild.1\tseq-1')
  })

  it('preserves fractional cM and leaves standalone sequence fields empty', () => {
    const genetic: CatalogMap = { ...map, type: 'Genetic', unit: 'cM',
      additionalInfo: { coordinateOrigin: 0, accessScope: 'organization', sourceReportURI: 'https://example.test/map' } }
    const point: CatalogMarker = { ...row, additionalInfo: { markerPositionDbId: 'p2', coordinate: 3.125, unit: 'cM' } }
    expect(markerTsv([point], genetic, [{ linkageGroupName: 'chr01',
      additionalInfo: { coordinateLimit: 3.125, unit: 'cM' } }])).toContain('3.125\tcM\tp2\turn:rice:map\tGenetic\t0\t\t\t\t\thttps://example.test/map')
  })

  it.each([{ mapDbId: 'other' }, { additionalInfo: { ...row.additionalInfo, unit: 'cM' as const } },
    { additionalInfo: { ...row.additionalInfo, referenceDbId: undefined } },
    { additionalInfo: { ...row.additionalInfo, coordinate: 1.25 } },
  ])('refuses to attribute a conflicting marker to the selected map', change => {
    const markers = [{ ...row, ...change }]
    expect(supportsMapDetails(markers, map, [group])).toBe(false)
    expect(() => markerTsv(markers, map, [group])).toThrow()
  })

  it.each([
    { linkageGroupName: 'chr02' },
    { additionalInfo: { ...row.additionalInfo, referenceDbId: 'seq-from-other-build' } },
    { additionalInfo: { ...row.additionalInfo, coordinate: 101 } },
    { position: 2 },
  ])('refuses a coordinate inconsistent with the declared linkage group %o', change => {
    const markers = [{ ...row, ...change }]
    expect(supportsMapDetails(markers, map, [group])).toBe(false)
    expect(() => markerTsv(markers, map, [group])).toThrow()
  })

  it('requires complete, unique linkage groups with matching units and unique marker IDs', () => {
    expect(supportsMapDetails([row], map, [])).toBe(false)
    expect(supportsMapDetails([row], { ...map, linkageGroupCount: 2 }, [group, group])).toBe(false)
    expect(supportsMapDetails([row, row], map, [group])).toBe(false)
    expect(supportsMapDetails([row], map, [{ ...group, additionalInfo: { ...group.additionalInfo, unit: 'cM' } }])).toBe(false)
  })

  it('protects spreadsheet cells in provenance too', () => {
    expect(markerTsv([row], { ...map, mapPUI: '=formula\tvalue' }, [group])).toContain("'=formula value")
  })
})
