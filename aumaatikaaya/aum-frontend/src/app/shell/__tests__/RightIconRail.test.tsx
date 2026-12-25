import { act, fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'

import { useReevuSidebarStore } from '@/platform/ai-runtime/reevuSidebarStore'
import { useNotificationStore } from '@/platform/notifications/notificationStore'
import { RightIconRail } from '../RightIconRail'
import { useRightRailStore } from '../rightRailStore'

beforeEach(() => {
  useReevuSidebarStore.setState({ isOpen: false })
  useNotificationStore.setState({ isCenterOpen: false, unreadCount: 0 })
  useRightRailStore.setState({ agentsOpen: false })
})

describe('RightIconRail', () => {
  it('toggles REEVU via its existing store and closes the Agents panel', () => {
    useRightRailStore.setState({ agentsOpen: true })
    render(<RightIconRail />)

    fireEvent.click(screen.getByRole('button', { name: 'Toggle REEVU' }))

    expect(useReevuSidebarStore.getState().isOpen).toBe(true)
    expect(useRightRailStore.getState().agentsOpen).toBe(false)
  })

  it('shows only REEVU and notifications on the rail', () => {
    render(<RightIconRail />)
    expect(screen.getAllByRole('button')).toHaveLength(2)
    expect(screen.queryByRole('button', { name: 'Toggle agents panel' })).not.toBeInTheDocument()
  })

  it('toggles notifications via its existing store', () => {
    render(<RightIconRail />)

    fireEvent.click(screen.getByRole('button', { name: 'Toggle notifications' }))
    expect(useNotificationStore.getState().isCenterOpen).toBe(true)

    fireEvent.click(screen.getByRole('button', { name: 'Toggle notifications' }))
    expect(useNotificationStore.getState().isCenterOpen).toBe(false)
  })

  it('synchronizes external and keyboard opens with the selected tool', () => {
    render(<RightIconRail />)
    act(() => useNotificationStore.getState().setCenterOpen(true))
    act(() => useReevuSidebarStore.getState().toggle())
    expect(useNotificationStore.getState().isCenterOpen).toBe(false)
    expect(screen.getByRole('button', { name: 'Toggle REEVU' })).toHaveAttribute('aria-pressed', 'true')
    act(() => useRightRailStore.getState().toggleAgents())
    expect(useReevuSidebarStore.getState().isOpen).toBe(false)
    act(() => useNotificationStore.getState().toggleCenter())
    expect(useRightRailStore.getState().agentsOpen).toBe(false)
  })

  it('shows the unread notification badge', () => {
    useNotificationStore.setState({ unreadCount: 3 })
    render(<RightIconRail />)

    expect(screen.getByText('3')).toBeInTheDocument()
    expect(screen.getByText('unread notifications')).toBeInTheDocument()
  })
})
