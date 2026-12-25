/**
 * Environment Monitor Page - Thin Adapter
 * Delegates to divisions/environment/sensors/EnvironmentMonitorPage
 */
import { EnvironmentMonitorPage } from '@/capabilities/field-research/environment/sensors/EnvironmentMonitorPage'

export function EnvironmentMonitor() {
  return <EnvironmentMonitorPage />
}

export default EnvironmentMonitor
