/**
 * AI Diagnostics Page (Thin Adapter)
 *
 * Keeps route-level wiring thin while the diagnostics surface lives in the
 * feature module.
 */

import { DiagnosticsDashboard } from "@/platform/ai-runtime/features/diagnostics/index";

export function AIDiagnostics() {
  return <DiagnosticsDashboard />;
}

export default AIDiagnostics;
