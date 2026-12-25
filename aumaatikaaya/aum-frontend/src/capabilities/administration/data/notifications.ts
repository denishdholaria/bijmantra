import type { ApiClientCore } from '@/lib/api/core/client'
import { z } from 'zod'

const record = z.object({
  id: z.string().uuid(),
  type: z.enum(['success', 'warning', 'error', 'info']),
  title: z.string(),
  message: z.string(),
  timestamp: z.number().int(),
  read: z.boolean(),
})
export type NotificationRecord = z.infer<typeof record>
const endpoint = '/api/v2/notifications'

export class NotificationService {
  constructor(private client: ApiClientCore) {}

  async getNotifications() {
    return record.array().parse(await this.client.get(endpoint))
  }

  async change(ids: string[], dismiss: boolean) {
    return z.object({ ok: z.literal(true) }).parse(await this.client.patch(endpoint, { ids, dismiss }))
  }

  async createNotification({ title, message, type }: Pick<NotificationRecord, 'type' | 'title' | 'message'>) {
    return record.parse(await this.client.post(endpoint, { title, message, type }))
  }
}
