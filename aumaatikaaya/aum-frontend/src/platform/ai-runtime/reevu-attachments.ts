import type { ReevuAttachmentSummary } from './reevu-ui-context'
import type { ReevuChatStreamRequestBody } from './reevu-chat-stream'

export type ToolCell = string | number | boolean | null
export type ToolSheet = { name: string; rows: ToolCell[][] }
export type ToolFile = { id: string; truncated: boolean; text?: string; sheets?: ToolSheet[] }

export interface ReevuAttachment extends ReevuAttachmentSummary {
  status: 'reading' | 'ready' | 'metadata_only'
  reason?: string
  preview?: string
  preview_truncated?: boolean
  image_data_url?: string
  toolFile?: ToolFile
}

const textExtensions = ['csv', 'json', 'jsonl', 'md', 'txt', 'tsv', 'yaml', 'yml', 'xml', 'log']
export const REEVU_ACCEPT = [...textExtensions, 'xlsx', 'xls', 'docx', 'pdf'].map(ext => '.' + ext).join(',') + ',image/*'
export const MAX_ATTACHMENTS = 6
const MAX_PREVIEW_CHARS = 6000

export function pendingAttachment(file: File): ReevuAttachment {
  return {
    id: crypto.randomUUID(),
    name: file.name,
    size: file.size,
    mime_type: file.type || 'application/octet-stream',
    status: 'reading',
  }
}

function readImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}

type Preview = { preview: string; preview_truncated: boolean; sheets?: ToolSheet[]; truncated?: boolean }

async function readWorkbook(bytes: Uint8Array): Promise<Preview> {
  // Isolate workbook parsing from the composer and bound time on malformed files.
  const worker = new Worker(new URL('./reevu-workbook.worker.ts', import.meta.url), { type: 'module' })
  try {
    return await new Promise<Preview>((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('Workbook timed out')), 15000)
      worker.onmessage = ({ data }) => {
        clearTimeout(timeout)
        if (data) resolve(data)
        else reject(new Error('Unreadable workbook'))
      }
      worker.onerror = () => {
        clearTimeout(timeout)
        reject(new Error('Workbook reader unavailable'))
      }
      worker.postMessage({ bytes, limit: MAX_PREVIEW_CHARS }, [bytes.buffer])
    })
  } finally {
    worker.terminate()
  }
}

export async function readAttachment(file: File, draft: ReevuAttachment): Promise<ReevuAttachment> {
  const limit = 2 * 1024 * 1024
  const infoOnly = (reason: string): ReevuAttachment => ({ ...draft, status: 'metadata_only', reason })
  const ext = file.name.split('.').pop()?.toLowerCase() ?? ''
  try {
    if (!file.size) return infoOnly('Empty file')
    if (file.type.startsWith('image/')) {
      return { ...draft, status: 'ready', image_data_url: await readImage(file) }
    }
    let result: Preview
    if (['xlsx', 'xls', 'docx', 'pdf'].includes(ext)) {
      if (file.size > 10 * 1024 * 1024) return infoOnly('Over 10 MB')
      const bytes = new Uint8Array(await file.arrayBuffer())
      if (ext === 'pdf') result = await (await import('./reevu-document')).previewPdf(bytes, limit)
      else if (ext === 'docx') result = (await import('./reevu-document')).previewWord(bytes, limit)
      else result = await readWorkbook(bytes)
    } else if (textExtensions.includes(ext) || file.type.startsWith('text/')) {
      const chunk = file.slice(0, limit)
      const text = await chunk.text()
      if (text.includes('\0')) return infoOnly('Use UTF-8 text')
      result = { preview: text.slice(0, limit), preview_truncated: text.length > limit || chunk.size < file.size }
    } else {
      return infoOnly('Unsupported format')
    }
    if (!result.preview.trim()) return infoOnly(ext === 'pdf' ? 'No selectable text found' : 'No readable content')
    const bytes = result.sheets ? undefined : new TextEncoder().encode(result.preview)
    const truncated = result.truncated ?? (result.preview_truncated || (bytes?.length ?? 0) > limit)
    const toolFile: ToolFile = result.sheets
      ? { id: draft.id, sheets: result.sheets, truncated }
      : { id: draft.id, text: new TextDecoder().decode(bytes?.subarray(0, limit), { stream: true }), truncated }
    return {
      ...draft, status: 'ready', toolFile,
      preview: result.preview.slice(0, MAX_PREVIEW_CHARS),
      preview_truncated: result.preview_truncated || result.preview.length > MAX_PREVIEW_CHARS,
    }
  } catch {
    return infoOnly('Could not read file')
  }
}

// Match chat_api.rs's 14,000 character limit. JSON escaping counts for task
// context, but history entries are interpolated as ordinary role/content text.
export function fitAttachmentPreviews(request: ReevuChatStreamRequestBody) {
  const entries = request.task_context.attached_context.map(entry => ({ ...entry }))
  request.task_context.attached_context = entries
  const files = entries.flatMap(entry => {
    if (entry.kind !== 'uploaded_file' || typeof entry.metadata?.content_preview !== 'string') return []
    const text = entry.metadata.content_preview
    const metadata: Record<string, unknown> = { ...entry.metadata, content_preview: '' }
    entry.metadata = metadata
    return [{ metadata, text, cost: JSON.stringify(text).length - 2 }]
  })
  if (!files.length) return
  const history = request.conversation_history
  const historyCost = () => history.reduce((size, item) => size + item.role.length + item.content.length + 3, 0)
  // Reserve space for the server's page/file and image labels.
  const available = 13800 - request.message.length - JSON.stringify(request.task_context).length
  const needed = Math.min(MAX_PREVIEW_CHARS, files.reduce((sum, file) => sum + file.cost, 0))
  while (history.length && available - historyCost() < needed) history.shift()
  let budget = available - historyCost()
  // Short files use only what they need. Share the rest between long files.
  files.sort((a, b) => a.cost - b.cost)
  files.forEach(({ metadata, text, cost }, index) => {
    const share = Math.max(0, Math.floor(budget / (files.length - index)))
    let end = text.length
    if (cost > share) {
      let start = 0
      while (start < end) {
        const mid = Math.ceil((start + end) / 2)
        if (JSON.stringify(text.slice(0, mid)).length - 2 <= share) start = mid
        else end = mid - 1
      }
      metadata.preview_truncated = true
    }
    // serde_json rejects a surrogate pair split by a preview boundary.
    const preview = text.slice(0, end).replace(/[\uD800-\uDBFF]$/, '')
    metadata.content_preview = preview
    if (!preview) metadata.ingestion_status = 'metadata_only'
    budget -= JSON.stringify(preview).length - 2
  })
}
