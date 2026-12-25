import { describe, expect, it } from 'vitest'
import { utils, write } from '@e965/xlsx'
import { strToU8, zipSync } from 'fflate'
import { pendingAttachment, readAttachment, fitAttachmentPreviews } from './reevu-attachments'
import { previewWorkbook } from './reevu-workbook'
import { buildReevuChatStreamRequest } from './reevu-chat-stream'

function workbook(format: 'xlsx' | 'xls') {
  const book = utils.book_new()
  const plots = utils.aoa_to_sheet([['Plot', 'Yield'], ['A', 13], ['B', 0]])
  utils.book_append_sheet(book, plots, 'Plots')
  utils.book_append_sheet(book, utils.aoa_to_sheet([['Crop'], ['Cotton']]), 'Details')
  utils.book_append_sheet(book, utils.aoa_to_sheet([['Sensitive']]), 'Private')
  utils.book_set_sheet_visibility(book, 'Private', 1)
  return new Uint8Array(write(book, { type: 'array', bookType: format }))
}

describe('REEVU previews', () => {
  it.each(['xlsx', 'xls'] as const)('extracts visible sheets and marks omitted content in %s', format => {
    const { preview, preview_truncated, sheets, truncated } = previewWorkbook(workbook(format), 6000)
    expect(preview).toContain('Sheet "Plots" (A1:B3, 3 rows × 2 columns)')
    expect(preview).toContain('Plot\tYield\n2\tA\t13\n3\tB\t0')
    expect(preview).toContain('Sheet "Details"')
    expect(preview).toContain('Cotton')
    expect(preview).not.toMatch(/Private|Sensitive/)
    expect(preview_truncated).toBe(true)
    expect(truncated).toBe(true)
    expect(sheets).toEqual([
      { name: 'Plots', rows: [['Plot', 'Yield'], ['A', 13], ['B', 0]] },
      { name: 'Details', rows: [['Crop'], ['Cotton']] },
    ])
  })

  it('reports the original range and includes formulas without calculating them', () => {
    const book = utils.book_new()
    const rows = Array.from({ length: 562 }, (_, i) => [i + 1, i + 2])
    const sheet = utils.aoa_to_sheet(rows)
    sheet.B2 = { t: 'n', f: 'A2+1', v: 19 }
    utils.book_append_sheet(book, sheet, 'Template')
    const bytes = new Uint8Array(write(book, { bookType: 'xlsx', type: 'array' }))
    const result = previewWorkbook(bytes, 6000)
    expect(result.sheets[0].rows).toHaveLength(562)
    expect(result.sheets[0].rows[1]).toEqual([2, '=A2+1 [cached 19]'])
    expect(result.truncated).toBe(false)
    expect(result.preview).toContain('A1:B562')
    expect(result.preview).toContain('=A2+1 [cached 19]')
    expect(result.preview.length).toBeLessThanOrEqual(6000)
    expect(result.preview_truncated).toBe(true)
  })

  it('rejects streams renamed to Excel', () => {
    expect(() => previewWorkbook(strToU8('not a workbook'), 6000)).toThrow()
  })

  it('reads Word body paragraphs without disclosing other archive parts', async () => {
    const bytes = zipSync({
      'word/document.xml': strToU8('<w:document xmlns:w="urn:word"><w:body><w:p><w:r><w:t>Field &amp; Lab</w:t></w:r></w:p></w:body></w:document>'),
      'word/comments.xml': strToU8('Private comment'),
    })
    const file = new File([new Uint8Array(bytes)], 'notes.DOCX')
    const result = await readAttachment(file, pendingAttachment(file))
    expect(result).toMatchObject({ status: 'ready', preview: 'Field & Lab\n', preview_truncated: false })
  })

  it.each(['broken.docx', 'unknown.bin'])('degrades %s to file information only', async name => {
    const file = new File(['secret'], name)
    const result = await readAttachment(file, pendingAttachment(file))
    expect(result.status).toBe('metadata_only')
    expect(result.preview).toBeUndefined()
    expect(result.reason).toBeTruthy()
  })

  it('rejects oversized documents before invoking a reader', async () => {
    const file = new File(['x'], 'large.xlsx')
    Object.defineProperty(file, 'size', { value: 10 * 1024 * 1024 + 1 })
    expect(await readAttachment(file, pendingAttachment(file))).toMatchObject({
      status: 'metadata_only', reason: 'Over 10 MB',
    })
  })

  it('shares the escaped request budget across files and preserves the latest question', () => {
    const request = buildReevuChatStreamRequest({
      pathname: '/reevu',
      message: 'Summarize',
      messages: [{ role: 'assistant', content: 'X'.repeat(12000) }, { role: 'user', content: 'Compare' }],
      routeTaskContextOverride: {
        attached_context: ['short', '\t'.repeat(6000), '"'.repeat(6000)].map((text, i) => ({
          kind: 'uploaded_file',
          entity_id: String(i),
          metadata: { content_preview: text, preview_truncated: false },
        })),
      },
    })
    fitAttachmentPreviews(request)
    expect(JSON.stringify(request).length).toBeLessThan(14000)
    expect(request.conversation_history).toEqual([{ role: 'user', content: 'Compare' }])
    const [small, ...large] = request.task_context.attached_context
    expect(small.metadata).toEqual({ content_preview: 'short', preview_truncated: false })
    for (const file of large) {
      expect(file.metadata?.preview_truncated).toBe(true)
      expect(String(file.metadata?.content_preview).length).toBeGreaterThan(2000)
    }
  })
})
