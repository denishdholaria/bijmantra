/**
 * Genomics data layer.
 */

import type { ApiClientCore } from '@/lib/api/core/client';

export class GenomicSelectionService {
  constructor(private client: ApiClientCore) {}
  getModels() { return this.client.get('/api/v2/genomic-selection/models'); }
  predict(data: any) { return this.client.post('/api/v2/genomic-selection/predict', data); }
  getSummary(params?: any) { return this.client.get('/api/v2/genomic-selection/summary').then((r: any) => r.data ?? r).catch(() => ({})); }
  getSummaryLegacy(params?: any) { return this.getSummary(params); }
}

export class QTLMappingService {
  constructor(private client: ApiClientCore) {}
  mapQTL(data: any) { return this.client.post('/api/v2/qtl-mapping/run', data); }
}

export class LDService {
  constructor(private client: ApiClientCore) {}
  computeLD(data: any) { return this.client.post('/api/v2/ld/compute', data); }
}
