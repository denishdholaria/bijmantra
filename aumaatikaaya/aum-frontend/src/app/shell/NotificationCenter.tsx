import { useEffect } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import { useNotificationStore } from '@/platform/notifications/notificationStore'
import { Bell, X, Check, AlertTriangle, Info, AlertCircle, Trash2 } from 'lucide-react'
import { cn } from '@/shared/lib/utils'

// Icons Map
const TypeIcons = {
  info: Info,
  success: Check,
  warning: AlertTriangle,
  error: AlertCircle
}

const TypeColors = {
  info: 'text-blue-500 bg-blue-50 dark:bg-blue-900/20',
  success: 'text-emerald-500 bg-emerald-50 dark:bg-emerald-900/20',
  warning: 'text-amber-500 bg-amber-50 dark:bg-amber-900/20',
  error: 'text-red-500 bg-red-50 dark:bg-red-900/20'
}

export function NotificationCenter({ className }: { className?: string } = {}) {
  const { 
    isCenterOpen, error, loading, refresh, 
    notifications, 
    toggleCenter, 
    markAllAsRead, 
    clearAll,
    markAsRead,
    clearNotification 
  } = useNotificationStore()

  useEffect(() => {
    if (!isCenterOpen) return
    const dismiss = (event: KeyboardEvent) => {
      if (event.key === 'Escape') useNotificationStore.getState().setCenterOpen(false)
    }
    window.addEventListener('keydown', dismiss)
    return () => window.removeEventListener('keydown', dismiss)
  }, [isCenterOpen])

  return (
    <AnimatePresence>
      {isCenterOpen && (
        <>
          {/* Backdrop */}
          <motion.div 
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={toggleCenter}
            className="fixed top-[var(--panel-top,0px)] bottom-0 left-0 right-[var(--panel-rail,0px)] z-[900] bg-black/20 backdrop-blur-sm dark:bg-black/40"
          />

          {/* Panel */}
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.12 }}
            className={cn("fixed right-[var(--panel-rail,0px)] max-w-full top-[var(--panel-top,0px)] bottom-0 z-[910] w-80 sm:w-96 bg-white/95 backdrop-blur-xl border-l border-slate-200 shadow-2xl dark:bg-slate-900/95 dark:border-slate-800 flex flex-col", className)}
          >
            {/* Header */}
            <div className="flex-none flex items-center justify-between p-4 border-b border-slate-200 dark:border-slate-800">
              <div className="flex items-center gap-2">
                <Bell className="w-5 h-5 text-slate-500" />
                <h2 className="font-semibold text-slate-800 dark:text-slate-200">Notifications</h2>
                <span className="text-xs font-medium bg-slate-100 px-2 py-0.5 rounded-full dark:bg-slate-800 text-slate-500">
                  {notifications.length}
                </span>
              </div>
              <div className="flex items-center gap-1">
                <button
                  onClick={clearAll} 
                  title="Clear All"
                  disabled={notifications.length === 0}
                  className="p-2 text-slate-400 hover:text-red-500 hover:bg-slate-100 rounded-lg transition-colors disabled:opacity-50"
                >
                  <Trash2 className="w-4 h-4" />
                </button>
                <button 
                  aria-label="Close notifications"
                  onClick={toggleCenter}
                  className="p-2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 rounded-lg transition-colors"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>
            </div>

            {/* List */}
            <div className="flex-1 overflow-y-auto p-4 space-y-3">
              {error ? <p role="alert">{error} <button onClick={() => void refresh()}>Retry</button></p>
              : loading ? <p role="status">Loading notifications…</p>
              : notifications.length === 0 ? (
                <div className="h-full flex flex-col items-center justify-center text-slate-400 gap-2 opacity-60">
                  <Bell className="w-12 h-12 stroke-1" />
                  <p>No new notifications</p>
                </div>
              ) : (
                notifications.map(n => (
                  <div 
                    key={n.id}
                    className={cn(
                      "relative group p-3 rounded-xl border transition-all hover:shadow-md",
                      n.read 
                        ? "bg-white border-slate-100 dark:bg-slate-800/50 dark:border-slate-800" 
                        : "bg-white border-emerald-100 shadow-sm ring-1 ring-emerald-500/20 dark:bg-slate-800 dark:border-slate-700"
                    )}
                  >
                    <div className="flex gap-3">
                      <div className={cn("flex-none w-8 h-8 rounded-full flex items-center justify-center", TypeColors[n.type])}>
                        {(() => {
                          const Icon = TypeIcons[n.type]
                          return <Icon className="w-4 h-4" />
                        })()}
                      </div>
                      <div className="flex-1 min-w-0">
                        <div className="flex items-start justify-between gap-2">
                          <p className={cn("text-sm font-medium truncate", n.read ? "text-slate-600 dark:text-slate-400" : "text-slate-900 dark:text-slate-100")}>
                            {n.title}
                          </p>
                          <span className="text-[10px] text-slate-400 whitespace-nowrap">
                            {new Date(n.timestamp).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                          </span>
                        </div>
                        <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 line-clamp-2">
                          {n.message}
                        </p>
                      </div>
                    </div>
                    
                    {!n.read && <button type="button" className="mt-1 text-sm underline" onClick={() => markAsRead(n.id)}>Mark read</button>}
                    <button
                      aria-label={'Dismiss ' + n.title}
                      onClick={(e) => {
                        e.stopPropagation()
                        clearNotification(n.id)
                      }}
                      className="absolute top-2 right-2 opacity-0 group-hover:opacity-100 focus:opacity-100 p-1 text-slate-400 hover:text-red-500 transition-all bg-white dark:bg-slate-800 rounded shadow-sm"
                    >
                      <X className="w-3 h-3" />
                    </button>
                  </div>
                ))
              )}
            </div>
            
            {/* Footer */}
            {notifications.some(n => !n.read) && (
              <div className="p-4 border-t border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50">
                <button
                  onClick={markAllAsRead}
                  className="w-full py-2 text-xs font-medium text-slate-600 hover:text-emerald-600 hover:bg-emerald-50 dark:text-slate-400 dark:hover:text-emerald-400 dark:hover:bg-emerald-900/20 rounded-lg transition-colors border border-slate-200 dark:border-slate-700 dashed"
                >
                  Mark all as read
                </button>
              </div>
            )}
          </motion.div>
        </>
      )}
    </AnimatePresence>
  )
}

export function Toaster() {
  // Toaster implementation stubbed out until robust solution (e.g. sonner) is integrated.
  return null
}
