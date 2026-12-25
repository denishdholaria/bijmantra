/**
 * Germplasm data layer — ports/adapters for backend communication.
 *
 * Ownership: capabilities/germplasm/data
 *
 * This layer owns the germplasm-specific API clients, mappers and schemas.
 * It uses the shared ApiClientCore as transport but declares germplasm-scoped
 * endpoints. Cross-capability code must not reach into this directory directly;
 * use the capability public boundary.
 *
 * Hexagonal note: ports/adapters are introduced here only because germplasm
 * has a real replaceable boundary (BrAPI + custom BijMantra endpoints). We do
 * not create generic repository abstractions for simple CRUD without need.
 */

import type { ApiClientCore } from '@/lib/api/core/client';
import type {
  ComparisonGermplasm,
  ComparisonTrait,
  ComparisonResult,
  GermplasmSearchResult,
  GermplasmSearchFilters,
} from '../domain/types';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';
import type { Germplasm } from '../domain/types';

// ── BrAPI germplasm — canonical CRUD (via /brapi/v2/germplasm) ──────────────
export class GermplasmService {
  constructor(private client: ApiClientCore) {}

  getGermplasm(page = 0, pageSize = 100, search?: string) {
    const params = new URLSearchParams({
      page: String(page),
      pageSize: String(pageSize),
    });
    if (search) params.append('germplasmName', search);
    return this.client.get<BrAPIListResponse<Germplasm>>(`/brapi/v2/germplasm?${params}`);
  }

  getGermplasmById(germplasmDbId: string) {
    return this.client.get<BrAPIResponse<Germplasm>>(`/brapi/v2/germplasm/${germplasmDbId}`);
  }

  createGermplasm(data: Partial<Germplasm>) {
    return this.client.post<BrAPIResponse<Germplasm>>('/brapi/v2/germplasm', data);
  }

  updateGermplasm(germplasmDbId: string, data: Partial<Germplasm>) {
    return this.client.put<BrAPIResponse<Germplasm>>(`/brapi/v2/germplasm/${germplasmDbId}`, data);
  }

  deleteGermplasm(germplasmDbId: string) {
    return this.client.delete(`/brapi/v2/germplasm/${germplasmDbId}`);
  }
}

// ── Collections (BijMantra extension) ───────────────────────────────────────
export class GermplasmCollectionService {
  constructor(private client: ApiClientCore) {}

  getCollections(params?: { type?: string; species?: string; curator?: string; search?: string; status?: string }) {
    const sp = new URLSearchParams();
    if (params?.type) sp.append('type', params.type);
    if (params?.species) sp.append('species', params.species);
    if (params?.curator) sp.append('curator', params.curator);
    if (params?.search) sp.append('search', params.search);
    if (params?.status) sp.append('status', params.status);
    const q = sp.toString();
    return this.client.get<{
      status: string;
      data: Array<{
        id: string;
        name: string;
        description: string;
        type: string;
        accession_count: number;
        species: string[];
        curator: string;
        updated_at: string;
        status: string;
      }>;
      count: number;
    }>(`/api/v2/collections${q ? `?${q}` : ''}`);
  }

  getStats() {
    return this.client.get<{
      status: string;
      data: {
        total_collections: number;
        total_accessions: number;
        unique_species: number;
        species_list: string[];
        unique_curators: number;
        by_type: Record<string, number>;
      };
    }>('/api/v2/collections/stats');
  }
}

// ── Comparison ───────────────────────────────────────────────────────────────
export class GermplasmComparisonService {
  constructor(private client: ApiClientCore) {}

  listGermplasm(params?: { search?: string; species?: string; status?: string; skip?: number; limit?: number }) {
    const sp = new URLSearchParams();
    if (params?.search) sp.set('search', params.search);
    if (params?.species) sp.set('species', params.species);
    if (params?.status) sp.set('status', params.status);
    if (params?.skip) sp.set('skip', String(params.skip));
    if (params?.limit) sp.set('limit', String(params.limit));
    const q = sp.toString();
    return this.client.get<{ data: ComparisonGermplasm[]; total: number }>(
      `/api/v2/germplasm-comparison/germplasm${q ? `?${q}` : ''}`,
    );
  }

  listTraits(params?: { category?: string }) {
    const sp = new URLSearchParams();
    if (params?.category) sp.set('category', params.category);
    const q = sp.toString();
    return this.client.get<{ data: ComparisonTrait[] }>(`/api/v2/germplasm-comparison/traits${q ? `?${q}` : ''}`);
  }

  compare(germplasmIds: string[], traitIds: string[] = []) {
    return this.client
      .post<{ data: ComparisonResult }>('/api/v2/germplasm-comparison/compare', {
        germplasm_ids: germplasmIds,
        trait_ids: traitIds,
      })
      .then((res) => res.data);
  }
}

// ── Search ───────────────────────────────────────────────────────────────────
export class GermplasmSearchService {
  constructor(private client: ApiClientCore) {}

  search(params: {
    query?: string;
    species?: string;
    origin?: string;
    collection?: string;
    trait?: string;
    page?: number;
    pageSize?: number;
  }) {
    const qp = new URLSearchParams();
    if (params.query) qp.append('query', params.query);
    if (params.species) qp.append('species', params.species);
    if (params.origin) qp.append('origin', params.origin);
    if (params.collection) qp.append('collection', params.collection);
    if (params.trait) qp.append('trait', params.trait);
    if (params.page) qp.append('page', String(params.page));
    if (params.pageSize) qp.append('pageSize', String(params.pageSize));
    const q = qp.toString() ? `?${qp}` : '';
    return this.client.get<{ results: GermplasmSearchResult[]; total: number }>(`/api/v2/germplasm-search${q}`);
  }

  getFilters() {
    return this.client.get<{ data: GermplasmSearchFilters }>('/api/v2/germplasm-search/filters');
  }

  getStatistics() {
    return this.client.get<{
      total_germplasm: number;
      species_count: number;
      collection_count: number;
      trait_count: number;
    }>('/api/v2/germplasm-search/statistics');
  }
}

// Factory helper — keeps construction consistent and testable
export function createGermplasmDataServices(client: ApiClientCore) {
  return {
    germplasmService: new GermplasmService(client),
    germplasmCollectionService: new GermplasmCollectionService(client),
    germplasmComparisonService: new GermplasmComparisonService(client),
    germplasmSearchService: new GermplasmSearchService(client),
  };
}
