/**
 * Genomics data layer.
 */

import type { ApiClientCore } from '@/lib/api/core/client';

export class GenomicSelectionService {
  constructor(private client: ApiClientCore) {}
  getModels() { return this.client.get('/api/v2/genomic-selection/models'); }
  getPredictions(params?: any) { return this.client.get('/api/v2/genomic-selection/predictions').then((r: any) => r.data ?? r); }
  getMethods() { return this.client.get('/api/v2/genomic-selection/methods'); }
  trainFromStorage(data: any) { return this.client.post('/api/v2/genomic-selection/train', data).catch(() => data); }
  predict(data: any) { return this.client.post('/api/v2/genomic-selection/predict', data); }
  getSummary(params?: any) { return this.client.get('/api/v2/genomic-selection/summary').then((r: any) => r.data ?? r); }
  getSummaryLegacy(params?: any) { return this.getSummary(params); }
}

export class QTLMappingService {
  constructor(private client: ApiClientCore) {}
  mapQTL(data: any) { return this.client.post('/api/v2/qtl-mapping/run', data); }
  getTraits() { return this.client.get('/api/v2/qtl-mapping/traits'); }
  getQTLs() { return this.client.get('/api/v2/qtl-mapping/qtls'); }
  getGWASResults() { return this.client.get('/api/v2/qtl-mapping/gwas'); }
  getQTLSummary() { return this.client.get('/api/v2/qtl-mapping/summary'); }
  getGOEnrichment() { return this.client.get('/api/v2/qtl-mapping/go-enrichment'); }
}

export class LDService {
  constructor(private client: ApiClientCore) {}
  computeLD(data: any) { return this.client.post('/api/v2/ld/compute', data); }
}
