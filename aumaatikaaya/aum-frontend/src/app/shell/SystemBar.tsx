import { useNavigate, useLocation } from 'react-router-dom'
import { cn } from '@/shared/lib/utils'
import { useAuthStore } from '@/platform/auth/auth'
import { SystemBarBrand, SystemBarControls } from '@/app/shell/SystemBarParts'
import { SHELL_DESKTOP_ROUTES } from '@/app/shell/shellNavigationResolver'

type SystemBarProps = {
  onToggleConsole?: () => void
  isConsoleOpen?: boolean
  immersive?: boolean
}

export function SystemBar({
  onToggleConsole: _onToggleConsole,
  isConsoleOpen: _isConsoleOpen,
  immersive = false,
}: SystemBarProps) {
  const navigate = useNavigate()
  const location = useLocation()
  const logout = useAuthStore((state) => state.logout)
  const isDesktop = SHELL_DESKTOP_ROUTES.has(location.pathname)

  const handleLogout = () => {
    logout()
    navigate('/login')
  }

  return (
    <header className={cn(
      'bg-shell-chrome border-shell relative z-50 flex shrink-0 items-center justify-between border-b text-shell backdrop-blur-xl',
      immersive ? 'h-12 px-3 sm:px-6' : 'shadow-shell h-14 px-4 sm:px-6',
    )}>
      <SystemBarBrand isDesktop={isDesktop} onGoHome={() => navigate('/gateway')} />
      <SystemBarControls hasRail={!isDesktop && !immersive} onLogout={handleLogout} immersive={immersive} />
    </header>
  )
}
