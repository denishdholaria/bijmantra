/**
 * simulation capability — public boundary.
 *
 * NOTE: do NOT re-export `./routes` here. Route modules import UI pages,
 * which import stores/auth — exporting them from this barrel drags the
 * whole component tree into every data-layer consumer's module graph and
 * creates module-init cycles (apiClient undefined at auth eval).
 * Route composition imports `@/capabilities/simulation/routes` directly.
 */
export { simulationManifest } from './manifest';
export * from './data/analysisClient';
