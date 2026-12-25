/**
 * App entry — delegates to app composition layer.
 *
 * Ownership: app/ (see src/app/App.tsx)
 * This file is a thin shim preserving the legacy import path `import App from '@/App'`
 * while the canonical implementation lives in `src/app/App.tsx` per §7.
 * Domain-specific code must NOT be added here.
 */

export { default } from '@/app/App';
export * from '@/app/App';
