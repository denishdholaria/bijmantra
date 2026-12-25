import { ApiClientCore } from '@/lib/api/core/client'

export interface ReevuBackendMessage {
  id: string
  conversation_id: string
  role: string
  content: string
}

export interface ReevuMessagePage {
  messages: ReevuBackendMessage[]
  nextCursor: string | null
}

export interface ReevuReadState {
  conversation_id: string
  last_read_message_id: string | null
  first_unread_message_id: string | null
  unread_count: number
}

export interface LoadReevuMessagesOptions {
  cursor?: string | null
  limit?: number
}

export async function loadReevuMessages(
  client: ApiClientCore,
  conversationId: string,
  options: LoadReevuMessagesOptions = {},
): Promise<ReevuMessagePage> {
  const params = new URLSearchParams()
  if (options.cursor) params.set('cursor', options.cursor)
  if (options.limit && options.limit > 0) params.set('limit', String(options.limit))

  const query = params.toString()
  const endpoint = `/api/v2/reevu/conversations/${conversationId}/messages${query ? `?${query}` : ''}`
  const messages = await client.get<ReevuBackendMessage[]>(endpoint)

  const limit = options.limit ?? 0
  const nextCursor =
    limit > 0 && messages.length === limit && messages.length > 0
      ? messages[messages.length - 1].id
      : null

  return { messages, nextCursor }
}

export async function getReevuReadState(
  client: ApiClientCore,
  conversationId: string,
): Promise<ReevuReadState> {
  return client.get<ReevuReadState>(
    `/api/v2/reevu/conversations/${conversationId}/read-state`,
  )
}

export async function markReevuConversationRead(
  client: ApiClientCore,
  conversationId: string,
): Promise<ReevuReadState> {
  return client.post<ReevuReadState>(
    `/api/v2/reevu/conversations/${conversationId}/read`,
  )
}

export async function markReevuConversationUnread(
  client: ApiClientCore,
  conversationId: string,
): Promise<ReevuReadState> {
  return client.post<ReevuReadState>(
    `/api/v2/reevu/conversations/${conversationId}/unread`,
  )
}