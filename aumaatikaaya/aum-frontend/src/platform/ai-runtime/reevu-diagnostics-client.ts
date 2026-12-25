import { ApiClientCore } from '@/lib/api/core/client'

export interface ReevuDiagnostics {
  provider: { status: string; error?: string }
  tools: { count: number; names: string[] }
  stores: {
    conversations: number
    messages: number
    case_files: number
    run_events: number
    todos: number
  }
  guidance_root: string
}

export interface ReevuSession {
  id: string
  user_id: string
  created_at: number
}

export async function getReevuDiagnostics(client: ApiClientCore): Promise<ReevuDiagnostics> {
  return client.get<ReevuDiagnostics>('/api/v2/reevu/diagnostics')
}

export async function listReevuSessions(client: ApiClientCore): Promise<ReevuSession[]> {
  return client.get<ReevuSession[]>('/api/v2/sessions')
}

export async function createReevuSession(client: ApiClientCore): Promise<ReevuSession> {
  return client.post<ReevuSession>('/api/v2/sessions')
}

export async function switchReevuSession(client: ApiClientCore, sessionId: string): Promise<ReevuSession> {
  return client.post<ReevuSession>('/api/v2/sessions/switch', { session_id: sessionId })
}