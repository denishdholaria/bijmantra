/**
 * Sensor Networks capability manifest — R3-A (authorized 2026-08-29).
 * Ownership: field-research (sub-capability).
 * Owning domain: field sensor networks (environmental/IoT telemetry).
 * Confirmed genuine field-research facility, NOT a general administration facility.
 */
export const sensorNetworksManifest = {
  id: 'sensor-networks',
  title: 'Sensor Networks',
  description: 'Field sensor devices, readings, telemetry and aggregation.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization', 'field'],
  navigation: {
    label: 'Sensor Networks',
    icon: 'Radio',
    section: 'field-research',
    order: 73,
    landingRoute: '/sensor-networks',
  },
  routes: [
    '/sensor-networks',
    '/sensor-networks/dashboard',
    '/sensor-networks/aggregates',
    '/sensor-networks/devices',
    '/sensor-networks/live',
    '/sensor-networks/alerts',
    '/sensor-networks/telemetry',
    '/sensor-networks/environment-link',
  ],
  ownerDomain: 'field-research/sensor-networks',
  lifecycle: 'active' as const,
};
