import type { ToolCell, ToolSheet } from './reevu-attachments'
import { read, utils, type CellObject } from '@e965/xlsx'
import { unzipSync } from 'fflate'

function cellText(cell?: CellObject): string {
  if (!cell) return ''
  const value = cell.w ?? String(cell.v ?? '')
  // Formulas and their saved values are evidence, never evaluated here.
  const text = cell.f ? `=${cell.f}${value ? ` [cached ${value}]` : ''}` : value
  return text.replace(/[\t\r\n]+/g, ' ')
}

export function previewWorkbook(data: Uint8Array, limit: number) {
  // Reject arbitrary text renamed to Excel (the parser otherwise guesses CSV).
  if (data[0] === 0x50 && data[1] === 0x4b) {
    let expanded = 0
    let workbook = false
    unzipSync(data, { filter(entry) {
      expanded += entry.originalSize
      if (expanded > 32 * 1024 * 1024) throw new Error('Workbook too large')
      if (entry.name === 'xl/workbook.xml') workbook = true
      return false
    } })
    if (!workbook) throw new Error('Missing workbook')
  } else if (![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1].every((b, i) => data[i] === b)) {
    throw new Error('Invalid workbook')
  }

  const book = read(data, { type: 'array', cellHTML: false, cellStyles: true, sheetRows: 10001 })
  const names = book.SheetNames.filter((_, i) => !book.Workbook?.Sheets?.[i]?.Hidden)
  const sheets = names.slice(0, 12)
  let truncated = sheets.length !== book.SheetNames.length
  let previewTruncated = false
  let cellsLeft = 150_000
  let bytesLeft = 8 * 1024 * 1024
  const encoder = new TextEncoder()
  const toolSheets: ToolSheet[] = []
  const perSheet = Math.floor(limit / Math.max(1, sheets.length)) - 2
  const previews = sheets.map(name => {
    const sheet = book.Sheets[name]
    if (!sheet?.['!ref']) return `Sheet "${name}" (empty)`
    const reference = sheet['!fullref'] ?? sheet['!ref']
    const { s, e } = utils.decode_range(reference)
    let text = `Sheet "${name}" (${reference}, ${e.r - s.r + 1} rows × ${e.c - s.c + 1} columns)\n`
    const lastColumn = Math.min(e.c, s.c + 127)
    if (lastColumn < e.c || e.r >= 10001) truncated = true
    const rows: ToolCell[][] = []
    for (let r = s.r; r <= Math.min(e.r, 10000); r++) {
      if (sheet['!rows']?.[r]?.hidden) {
        truncated = true
        continue
      }
      const cells: ToolCell[] = []
      const display: string[] = []
      for (let c = s.c; c <= lastColumn; c++) {
        const hidden = sheet['!cols']?.[c]?.hidden
        if (hidden) truncated = true
        const cell: CellObject | undefined = hidden ? undefined : sheet[utils.encode_cell({ r, c })]
        const label = cellText(cell)
        display.push(label)
        const value = cell?.f ? label : typeof cell?.v === 'number' || typeof cell?.v === 'boolean' ? cell.v : label || null
        cells.push(value ?? null)
      }
      if (!display.some(Boolean)) continue
      if (text.length <= perSheet) text += `${r + 1}\t${display.join('\t')}\n`
      if (text.length > perSheet) previewTruncated = true
      const sizes = cells.map(cell => typeof cell === 'string' ? encoder.encode(cell).length : 0)
      cellsLeft -= cells.length
      bytesLeft -= sizes.reduce((a, b) => a + b, 0)
      if (cellsLeft < 0 || bytesLeft < 0 || sizes.some(size => size > 32767)) {
        truncated = true
        break
      }
      rows.push(cells)
    }
    if (rows.length) toolSheets.push({ name, rows })
    return text.slice(0, perSheet).replace(/[\uD800-\uDBFF]$/, '')
  })
  return {
    preview: toolSheets.length ? previews.join('\n') : '',
    preview_truncated: truncated || previewTruncated,
    sheets: toolSheets,
    truncated,
  }
}
