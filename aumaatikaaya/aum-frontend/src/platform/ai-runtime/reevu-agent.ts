/** REEVU's authenticated tool catalog and request-local execution contract. */
import { z } from 'zod'

const toolName = z.string().regex(/^[a-z][a-z0-9_]{0,80}$/)
const toolSpec = z.object({
  name: toolName,
  description: z.string(),
  input_schema: z.object({
    properties: z.record(z.string(), z.object({
      type: z.string().optional(),
      enum: z.array(z.unknown()).optional(),
      description: z.string().optional(),
      minimum: z.number().optional(),
      maximum: z.number().optional(),
    }).passthrough()).optional(),
    required: z.array(z.string()).optional(),
  }),
})
export type ToolSpec = z.infer<typeof toolSpec>
export type ToolCall = { name: string; arguments: Record<string, unknown> }
export type ToolPlan = { calls: ToolCall[]; allowTools?: boolean }
export const noTools: ToolPlan = { calls: [] }

export async function discoverTools(token: string, signal: AbortSignal): Promise<ToolSpec[]> {
  const response = await fetch('/api/v2/reevu/tools/specs', {
    headers: { Authorization: `Bearer ${token}` },
    cache: 'no-store',
    signal,
  })
  if (!response.ok) throw new Error('Unable to load tools')
  return z.array(toolSpec).parse(await response.json())
}

export const toolResult = z.object({
  type: z.literal('tool_result'),
  name: toolName,
  request_id: z.string(),
  duration_ms: z.number().nonnegative(),
  step: z.number().int().positive().optional(),
  result_sha256: z.string().regex(/^[a-f0-9]{64}$/).optional(),
  output: z.unknown(),
  artifact: z.object({
    file_name: z.string().regex(/^[a-z0-9 _.-]+\.(xlsx|svg|txt)$/i),
    mime_type: z.string().regex(/^(application\/vnd\.openxmlformats-officedocument\.spreadsheetml\.sheet|image\/svg\+xml|text\/plain)(; *charset=utf-8)?$/i),
    data_base64: z.string().max(16 * 1024 * 1024).base64(),
  }).nullish(),
})
export type ToolResult = z.infer<typeof toolResult>

export function downloadToolArtifact(artifact: NonNullable<ToolResult['artifact']>) {
  const bytes = Uint8Array.from(atob(artifact.data_base64), c => c.charCodeAt(0))
  // Even plots are opaque downloads. Never embed markup supplied by a tool.
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }))
  const link = document.createElement('a')
  link.download = artifact.file_name
  link.href = url
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}
