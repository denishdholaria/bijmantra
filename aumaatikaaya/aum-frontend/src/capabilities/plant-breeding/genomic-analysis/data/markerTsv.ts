import type { CatalogLinkageGroup, CatalogMap, CatalogMarker } from './genomic-maps'

function spreadsheetCell(value: string) {
  const text = value.replace(/[\t\r\n]+/g, ' ')
  return /^\s*[=+\-@＝＋－＠]/.test(text) ? `'${text}` : text
}

export function supportsMapDetails(rows: CatalogMarker[], map: CatalogMap, groups: CatalogLinkageGroup[]) {
  const physical = map.type === 'Physical'
  const context = map.additionalInfo
  if (!context || !map.mapPUI || (!physical && map.type !== 'Genetic') || map.unit !== (physical ? 'bp' : 'cM') ||
      context.coordinateOrigin !== (physical ? 1 : 0) || (physical && !context.referenceSetDbId) ||
      !groups.length || groups.length !== map.linkageGroupCount) return false
  const byName = new Map(groups.map(group => [group.linkageGroupName, group.additionalInfo]))
  if (byName.size !== groups.length) return false
  for (const [name, group] of byName) {
    if (!name || !group || group.unit !== map.unit || !Number.isFinite(group.coordinateLimit) ||
        group.coordinateLimit < context.coordinateOrigin ||
        (physical && (!group.referenceDbId || !Number.isSafeInteger(group.coordinateLimit)))) return false
  }
  const seen = new Set<string>()
  return rows.every(row => {
    const point = row.additionalInfo
    const group = byName.get(row.linkageGroupName)
    if (!point?.markerPositionDbId || seen.has(point.markerPositionDbId)) return false
    seen.add(point.markerPositionDbId)
    return !!group && row.mapDbId === map.mapDbId && row.mapName === map.mapName && point.unit === map.unit &&
      point.referenceDbId === group.referenceDbId && Number.isFinite(point.coordinate) &&
      point.coordinate >= context.coordinateOrigin && point.coordinate <= group.coordinateLimit &&
      (row.position === undefined || row.position === point.coordinate) &&
      (!physical || Number.isSafeInteger(point.coordinate))
  })
}

export function markerTsv(rows: CatalogMarker[], map?: CatalogMap, groups: CatalogLinkageGroup[] = []) {
  if (map && !supportsMapDetails(rows, map, groups)) throw new Error('Cannot verify marker coordinates against this map.')
  const header = ['Marker', 'Variant ID', 'Map', 'Map ID', 'Linkage group', 'Position', 'Unit']
  if (map) header.push('Marker position ID', 'Map PUI', 'Map type', 'Coordinate origin', 'Reference set ID',
    'Reference set name', 'Assembly PUI', 'Reference sequence ID', 'Map report URI', 'Map report SHA-256')
  const lines = rows.map(row => {
    const point = row.additionalInfo
    const cells = [row.variantName, row.variantDbId, row.mapName, row.mapDbId, row.linkageGroupName,
      String(point.coordinate), point.unit]
    if (map) {
      const context = map.additionalInfo
      cells.push(point.markerPositionDbId, map.mapPUI, map.type, String(context.coordinateOrigin),
        context.referenceSetDbId ?? '', context.referenceSetName ?? '', context.assemblyPUI ?? '',
        point.referenceDbId ?? '', context.sourceReportURI ?? '', context.sourceReportSHA256 ?? '')
    }
    return cells.map(spreadsheetCell).join('\t')
  })
  return [header.join('\t'), ...lines].join('\n') + '\n'
}
