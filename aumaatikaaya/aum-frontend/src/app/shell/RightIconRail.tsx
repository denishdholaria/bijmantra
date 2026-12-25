import { useEffect } from 'react'
import { Bell, MessageCircleMore } from 'lucide-react'
import { cn } from '@/shared/lib/utils'
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import { useReevuSidebarStore } from '@/platform/ai-runtime/reevuSidebarStore'
import { useNotificationStore } from '@/platform/notifications/notificationStore'
import { useRightRailStore } from '@/app/shell/rightRailStore'

type RailPanelId = 'reevu' | 'notifications'

function closeOthers(panel: RailPanelId | 'agents') {
  if (panel !== 'reevu') useReevuSidebarStore.getState().close()
  if (panel !== 'notifications') useNotificationStore.getState().setCenterOpen(false)
  if (panel !== 'agents') useRightRailStore.getState().setAgentsOpen(false)
}

export function RightIconRail() {
  const reevuOpen = useReevuSidebarStore((state) => state.isOpen)
  const notificationsOpen = useNotificationStore((state) => state.isCenterOpen)
  const unreadCount = useNotificationStore((state) => state.unreadCount)
  // Header, keyboard shortcuts and programmatic opens use the same stores.
  useEffect(() => {
    const offChat = useReevuSidebarStore.subscribe((next, prev) => {
      if (next.isOpen && !prev.isOpen) closeOthers('reevu')
    })
    const offInbox = useNotificationStore.subscribe((next, prev) => {
      if (next.isCenterOpen && !prev.isCenterOpen) closeOthers('notifications')
    })
    const offAgents = useRightRailStore.subscribe((next, prev) => {
      if (next.agentsOpen && !prev.agentsOpen) closeOthers('agents')
    })
    return () => {
      offChat()
      offInbox()
      offAgents()
      useRightRailStore.getState().setAgentsOpen(false)
    }
  }, [])

  const activePanel: RailPanelId | null = reevuOpen
    ? 'reevu'
    : notificationsOpen
      ? 'notifications'
      : null

  const togglePanel = (panel: RailPanelId) => {
    if (panel === 'reevu') useReevuSidebarStore.getState().toggle()
    if (panel === 'notifications') useNotificationStore.getState().toggleCenter()
  }

  const buttonClass = (panel: RailPanelId) => cn(
    'relative flex h-11 w-full items-center justify-center rounded-xl transition-colors focus-visible:ring-2 focus-visible:ring-ring',
    activePanel === panel
      ? 'bg-primary/10 text-primary ring-1 ring-inset ring-primary/25 before:absolute before:-left-1.5 before:h-6 before:w-0.5 before:rounded-full before:bg-primary'
      : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell',
  )

  return (
    <TooltipProvider delayDuration={150}>
      <aside
        aria-label="Right panel toggles"
        className="bg-shell-chrome border-shell hidden w-[var(--panel-rail)] shrink-0 flex-col border-l md:flex"
      >
        <nav aria-label="Assistant panels" className="flex flex-col gap-2 px-1.5 py-3">
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                onClick={() => togglePanel('reevu')}
                aria-pressed={activePanel === 'reevu'}
                aria-label="Toggle REEVU"
                className={buttonClass('reevu')}
              >
                <span className="flex flex-col items-center gap-0.5 text-primary">
                  <MessageCircleMore className="h-5 w-5" />
                  <span className="text-[9px] font-semibold tracking-wide">REEVU</span>
                </span>
              </button>
            </TooltipTrigger>
            <TooltipContent side="left" className="text-xs">REEVU (Ctrl+/ or ⌘/)</TooltipContent>
          </Tooltip>

          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                onClick={() => togglePanel('notifications')}
                aria-pressed={activePanel === 'notifications'}
                aria-label="Toggle notifications"
                className={buttonClass('notifications')}
              >
                <Bell className="h-5 w-5" />
                {unreadCount > 0 && (
                  <span className="absolute right-1 top-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-red-500 px-0.5 text-[9px] font-bold text-white">
                    {unreadCount > 9 ? '9+' : unreadCount}
                    <span className="sr-only">unread notifications</span>
                  </span>
                )}
              </button>
            </TooltipTrigger>
            <TooltipContent side="left" className="text-xs">Notifications</TooltipContent>
          </Tooltip>
        </nav>
      </aside>
    </TooltipProvider>
  )
}

export default RightIconRail
