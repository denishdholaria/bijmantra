import { useNavigate, useLocation } from 'react-router-dom'
import { useAuthStore } from '@/platform/auth/auth'
import { SystemBarBrand, SystemBarControls } from '@/app/shell/SystemBarParts'
import { SHELL_DESKTOP_ROUTES } from '@/app/shell/shellNavigationResolver'

type SystemBarProps = {
  onToggleConsole?: () => void
  isConsoleOpen?: boolean
}

export function SystemBar({
  onToggleConsole: _onToggleConsole,
  isConsoleOpen: _isConsoleOpen,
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
    <header className="bg-shell-chrome border-shell shadow-shell relative z-50 flex h-14 items-center justify-between border-b px-4 text-shell backdrop-blur-xl sm:px-6 flex-shrink-0">
      <SystemBarBrand isDesktop={isDesktop} onGoHome={() => navigate('/gateway')} />
      <SystemBarControls onLogout={handleLogout} />
    </header>
  )
}
