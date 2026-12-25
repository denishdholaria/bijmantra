import { unzipSync, strFromU8 } from 'fflate'

export function previewWord(bytes: Uint8Array, limit: number) {
  const part = 'word/document.xml'
  const files = unzipSync(bytes, { filter: entry =>
    entry.name === part && entry.originalSize <= 8 * 1024 * 1024,
  })
  if (!files[part]) throw new Error('Missing or oversized document body')
  const xml = strFromU8(files[part])
  if (xml.includes('<!DOCTYPE')) throw new Error('Unexpected XML declaration')
  const doc = new DOMParser().parseFromString(xml, 'application/xml')
  if (doc.querySelector('parsererror')) throw new Error('Invalid document')
  let text = ''
  for (const paragraph of doc.getElementsByTagNameNS('*', 'p')) {
    for (const run of paragraph.getElementsByTagNameNS('*', 't')) text += run.textContent
    text += '\n'
    if (text.length > limit) break
  }
  return { preview: text.slice(0, limit), preview_truncated: text.length > limit }
}

export async function previewPdf(bytes: Uint8Array, limit: number) {
  const [pdf, worker] = await Promise.all([
    import('pdfjs-dist'),
    import('pdfjs-dist/build/pdf.worker.min.mjs?url'),
  ])
  pdf.GlobalWorkerOptions.workerSrc = worker.default
  const task = pdf.getDocument({ data: bytes, useWorkerFetch: false, disableFontFace: true })
  try {
    const document = await task.promise
    let text = ''
    let incomplete = document.numPages > 30
    for (let n = 1; n <= Math.min(document.numPages, 30); n++) {
      const page = await document.getPage(n)
      const content = await page.getTextContent()
      const lines = content.items.map(item => 'str' in item ? item.str + (item.hasEOL ? '\n' : ' ') : '').join('').trim()
      page.cleanup()
      if (lines) text += `Page ${n} of ${document.numPages}\n${lines}\n`
      else incomplete = true
      if (text.length > limit) break
    }
    return { preview: text.slice(0, limit), preview_truncated: incomplete || text.length > limit }
  } finally {
    await task.destroy()
  }
}
