import { create } from 'zustand'
import { apiClient } from '@/lib/api-client'

export type NotificationType = 'info' | 'success' | 'warning' | 'error'

export interface Notification {
  id: string
  title: string
  message: string
  type: NotificationType
  timestamp: number
  read: boolean
  source?: string // App ID
  action?: {
    label: string
    onClick: () => void
  }
}

interface NotificationState {
  notifications: Notification[]
  error: string | null
  loading: boolean
  connect: (identity: string | null) => () => void
  refresh: () => Promise<void>
  unreadCount: number
  isCenterOpen: boolean

  addNotification: (notification: Omit<Notification, 'id' | 'timestamp' | 'read'>) => void
  markAsRead: (id: string) => void
  markAllAsRead: () => void
  clearNotification: (id: string) => void
  removeNotification: (id: string) => void
  clearAll: () => void
  toggleCenter: () => void
  setCenterOpen: (open: boolean) => void
}


// Keep a session view only. Discard in-flight responses on identity changes.
export const useNotificationStore = create<NotificationState>()((set, get) => {
  let session = 0
  let request = 0
  let connected = false

  const refresh = async () => {
    if (!connected) return
    const version = ++request
    try {
      const notifications = await apiClient.notificationService.getNotifications()
      if (request === version) set({
        notifications, unreadCount: notifications.filter(item => !item.read).length, error: null, loading: false,
      })
    } catch {
      if (request === version) set({ error: 'Could not load notifications.', loading: false, notifications: [], unreadCount: 0 })
    }
  }

  const write = async (operation: () => Promise<unknown>) => {
    if (!connected) return
    const current = session
    try {
      await operation()
      if (current === session) await refresh()
    } catch {
      if (current === session) set({ error: 'Could not save your notification change.' })
    }
  }

  const change = (dismiss: boolean, id?: string) => {
    const ids = get().notifications.filter(item => (!id || item.id === id) && (dismiss || !item.read)).map(item => item.id)
    if (ids.length) void write(() => apiClient.notificationService.change(ids, dismiss))
  }

  const empty = { notifications: [], unreadCount: 0, isCenterOpen: false, error: null, loading: false }
  return {
    ...empty,
    refresh,
    connect: identity => {
      const current = ++session
      request++
      connected = Boolean(identity)
      set({ ...empty, loading: connected })
      void refresh()
      return () => {
        if (current !== session) return
        session++
        request++
        connected = false
        set(empty)
      }
    },
    addNotification: input => { void write(() => apiClient.notificationService.createNotification(input)) },
    markAsRead: id => change(false, id),
    markAllAsRead: () => change(false),
    clearNotification: id => change(true, id),
    removeNotification: id => change(true, id),
    clearAll: () => change(true),
    toggleCenter: () => set(state => ({ isCenterOpen: !state.isCenterOpen })),
    setCenterOpen: isCenterOpen => set({ isCenterOpen }),
  }
})
