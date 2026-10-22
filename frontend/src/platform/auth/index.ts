/**
 * Platform auth — cross-cutting authentication infrastructure.
 * Ownership: platform/auth
 * Capability-neutral. Capabilities depend on platform/auth, not vice versa.
 */
export * from '@/platform/auth';
export * from '@/platform/auth/auth';
export { CapabilityProtectedRoute } from '@/components/CapabilityProtectedRoute';
export { ProtectedRoute } from '@/components/ProtectedRoute';
