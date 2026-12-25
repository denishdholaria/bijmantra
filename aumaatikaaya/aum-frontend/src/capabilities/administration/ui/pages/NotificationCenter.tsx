import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { useNotificationStore } from '@/platform/notifications/notificationStore'

export function NotificationCenter() {
  const [unread, setUnread] = useState(false)
  const inbox = useNotificationStore()
  const items = inbox.notifications.filter(item => !unread || !item.read)
  return <section className="max-w-3xl space-y-4">
    <h1 className="text-2xl font-bold">Notification Center</h1>
    <p className="text-muted-foreground">Your latest 100 notifications in this organization.</p>
    <div className="flex flex-wrap gap-2">
      <Button variant="outline" aria-pressed={unread} onClick={() => setUnread(!unread)}>Unread only</Button>
      <Button disabled={!inbox.unreadCount} onClick={inbox.markAllAsRead}>Mark visible inbox read</Button>
      <Button variant="outline" onClick={() => void inbox.refresh()}>Refresh</Button>
    </div>
    {inbox.loading ? <p role="status">Loading notifications…</p>
      : inbox.error ? <p role="alert">{inbox.error}</p>
      : items.length === 0 ? <p>No {unread ? 'unread ' : ''}notifications.</p>
      : items.map(item => <article key={item.id} className="space-y-2 rounded-lg border p-4">
          <h2 className="font-semibold">{item.title}</h2>
          <p className="break-words">{item.message}</p>
          <p className="text-sm text-muted-foreground">{item.type} · {new Date(item.timestamp).toLocaleString()} · {item.read ? 'Read' : 'Unread'}</p>
          {!item.read && <Button onClick={() => inbox.markAsRead(item.id)}>Mark read</Button>}
          <Button variant="ghost" onClick={() => inbox.clearNotification(item.id)}>Dismiss</Button>
        </article>)}
  </section>
}
