/**
 * Study Service — capability-owned Study read/write operations.
 *
 * Ownership: capabilities/plant-breeding/breeding-workflows/data
 * Transport: ApiClientCore (canonical ordinary HTTP path) via the
 * platform-owned authenticated instance. No dependency on the legacy
 * `apiClient` service registry.
 *
 * Contract (trial/study cell, frozen `platform/boundary-trial/openapi/trial-v1.json`):
 * - POST /api/v2/trials/studies (idempotent register; code unique per tenant)
 * - GET  /api/v2/trials/studies?page=&pageSize= (1-based page; cell-owned
 *   envelope `{ data, pagination: { page, pageSize, total } }`)
 * - GET  /api/v2/trials/studies/{publicId} (unwrapped Study view)
 *
 * The cell is the authoritative Study owner. Its registry is append-only:
 * there is no update, delete, archive, or lifecycle operation, so this
 * service exposes none. Component refs (trial/location/season) are opaque
 * UUIDv7s, existence-gated in-tenant by the cell and never resolved here.
 *
 * Consumer-facing envelope: `getStudies` keeps the historical list envelope
 * (`result.data` + `metadata.pagination.totalCount`, 0-based page) so existing
 * consumers are unchanged; the cell translation stays inside this boundary.
 */

import { ApiClientCore } from "@/lib/api/core/client";
import { platformTransport } from "@/platform/auth/transport";
import { StableCreateIdentity } from "@/shared/lib/uuid";
import { devIdentityHeaders } from "@/config";
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';
import type { StudyCreateInput, StudyRecord } from '../domain/types';

const STUDIES_PATH = '/api/v2/trials/studies';

interface CellStudyView {
  publicId: string;
  code: string;
  name: string;
  trialId: string;
  locationId: string;
  seasonId: string;
  studyType?: string;
  description?: string;
  layoutRefs: string[];
  replayed: boolean;
}

interface CellStudyList {
  data: CellStudyView[];
  pagination: { page: number; pageSize: number; total: number };
}

function toRecord(view: CellStudyView): StudyRecord {
  return {
    studyDbId: view.publicId,
    code: view.code,
    studyName: view.name,
    trialDbId: view.trialId,
    locationDbId: view.locationId,
    seasonDbId: view.seasonId,
    studyType: view.studyType,
    studyDescription: view.description,
    layoutRefs: view.layoutRefs,
    replayed: view.replayed,
  };
}

function withDevHeaders(options?: RequestInit): RequestInit {
  const headers = devIdentityHeaders();
  if (Object.keys(headers).length === 0) return options;
  return {
    ...options,
    headers: {
      ...headers,
      ...options?.headers,
    },
  };
}

export class StudyService {
  private readonly identities = new StableCreateIdentity();

  constructor(private client: ApiClientCore) {}

  /**
   * Get list of studies. Page is 0-based for consumers; the cell contract
   * is 1-based, so the translation happens here.
   */
  async getStudies(page = 0, pageSize = 100): Promise<BrAPIListResponse<StudyRecord>> {
    const response = await this.client.get<CellStudyList>(
      `${STUDIES_PATH}?page=${page + 1}&pageSize=${pageSize}`,
      withDevHeaders(),
    );
    const total = response.pagination.total;
    return {
      metadata: {
        datafiles: [],
        pagination: {
          currentPage: page,
          pageSize,
          totalCount: total,
          totalPages: Math.ceil(total / pageSize),
        },
        status: [],
      },
      result: { data: response.data.map(toRecord) },
    };
  }

  /**
   * Get study by ID (cell publicId UUIDv7), unwrapped entity.
   */
  async getStudy(studyDbId: string): Promise<StudyRecord> {
    const view = await this.client.get<CellStudyView>(
      `${STUDIES_PATH}/${studyDbId}`,
      withDevHeaders(),
    );
    return toRecord(view);
  }

  /**
   * Register a new study. Idempotent: a stable publicId + idempotencyKey are
   * minted per distinct payload, so a retried submit replays the original
   * registration instead of creating a duplicate.
   */
  async createStudy(input: StudyCreateInput): Promise<StudyRecord> {
    const payload = {
      code: input.code,
      name: input.studyName,
      trialId: input.trialDbId,
      locationId: input.locationDbId,
      seasonId: input.seasonDbId,
      studyType: input.studyType,
      description: input.studyDescription,
      layoutRefs: input.layoutRefs ?? [],
    };
    const identity = this.identities.get('study', payload);
    try {
      const view = await this.client.post<CellStudyView>(STUDIES_PATH, {
        ...payload,
        publicId: identity.publicId,
        idempotencyKey: identity.idempotencyKey,
      }, withDevHeaders());
      return toRecord(view);
    } catch (error) {
      this.identities.clear('study', payload);
      throw error;
    }
  }
}

// Capability-owned Study instance on the platform-owned canonical
// transport (credentials mirror the auth store lifecycle). Existing
// consumers (`studyService.*`) are unchanged.
export const studyService = new StudyService(platformTransport);
