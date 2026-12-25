/**
 * Legacy AI Assistant route.
 *
 * The server-backed prototype chat is canonicalized on the REEVU path. This
 * route remains only as a compatibility redirect so the application does not
 * maintain a second browser-to-vendor chat implementation.
 */
import { Navigate } from 'react-router-dom'

export function AIAssistant() {
  return <Navigate to="/reevu" replace />
}
