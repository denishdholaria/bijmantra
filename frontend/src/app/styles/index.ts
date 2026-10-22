/**
 * App styles — global design infrastructure.
 * Ownership: app/styles
 * Global tokens live in shared/design; app-level style orchestration here.
 * Capability-specific styling stays inside the owning capability when practical.
 */

// Global CSS is imported via main.tsx / App.tsx; this module exists to
// establish ownership and allow future style composition without scattering.
export const appStylesMarker = true;
