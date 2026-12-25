/**
 * App shell — canonical barrel for desktop shell composition.
 * Ownership: app/shell
 * Implements shell; framework/shell is now shim.
 */

export { BijMantraDesktop } from './BijMantraDesktop';
export { ShellSubsystemBoundary } from './ShellSubsystemBoundary';
export { DivisionNavigation } from './DivisionNavigation';
export { DesktopWorkbench } from './DesktopWorkbench';
export { SystemBar } from './SystemBar';
export { Dock } from './Dock';
export { ShellSidebar } from './ShellSidebar';
export { NotificationCenter } from './NotificationCenter';
export { CommandPalette } from './CommandPalette';
export { ContextMenu } from './ContextMenu';
export type { DockApp, ShellModule } from './types';
