import { generateIdempotencyKey, generateUuid7 } from '@/shared/lib/uuid';

import { authBearerHeader } from '@/platform/auth/current-token';

/**
 * Frozen seedlot cell contract client (OpenAPI `seedlot-v1.json`).
 *
 * Retained for contract tests. No AuMaatiKaaya research screen mounts this
 * adjustment workflow. It speaks the Rust boundary contract exactly — camelCase
 * fields, integer `quantityScaled` (10^6 scale), the unit enum `g | kg |
 * seed`, and the stable denial-code envelope. It attaches the verified OIDC
 * bearer token when Keycloak is active and opt-in development identity
 * headers only when both `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are
 * set (mirroring the gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Non-responsibilities: no BrAPI shaping, no legacy api-client, no cache
 * ownership (TanStack Query owns cache state in the organ).
 */

export type SeedLotAdjustmentType =
  | 'increase'
  | 'decrease'
  | 'correction'
  | 'reservation'
  | 'release';

export type SeedLotAdjustmentUnit = 'g' | 'kg' | 'seed';

export interface CreateSeedLotAdjustment {
  seedLotDbId: string;
  quantityScaled: number;
  unit: SeedLotAdjustmentUnit;
  adjustmentType: SeedLotAdjustmentType;
  idempotencyKey: string;
  reason: string;
  publicId?: string;
}

export interface SeedLotAdjustment {
  publicId: string;
  seedLotDbId: string;
  quantityScaled: number;
  unit: SeedLotAdjustmentUnit;
  adjustmentType: SeedLotAdjustmentType;
  sequence: number;
  replayed: boolean;
}

export interface SeedLotAdjustmentList {
  data: SeedLotAdjustment[];
  pagination: {
    page: number;
    pageSize: number;
    total: number;
  };
}

export interface SeedLotApiErrorBody {
  success: false;
  error: {
    code: string;
    message: string;
  };
}

export class SeedlotApiError extends Error {
  readonly code: string;
  readonly status: number;

  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'SeedlotApiError';
    this.code = code;
    this.status = status;
  }
}

const ADJUSTMENTS_URL = '/api/v2/seed-inventory/adjustments';

/** Quantity scale of the frozen contract: 1 unit = 10^6 scaled. */
export const QUANTITY_SCALE = 1_000_000;

function devIdentityHeaders(): Record<string, string> {
  const tenant = import.meta.env.VITE_DEV_TENANT_ID as string | undefined;
  const actor = import.meta.env.VITE_DEV_ACTOR_ID as string | undefined;
  if (tenant && actor) {
    return { 'x-tenant-id': tenant, 'x-actor-id': actor };
  }
  return {};
}

async function request<T>(
  url: string,
  init: RequestInit,
): Promise<T> {
  const headers: Record<string, string> = {
    accept: 'application/json',
    ...devIdentityHeaders(),
    ...(init.headers as Record<string, string> | undefined),
  };
  const authorization = authBearerHeader();
  if (authorization) {
    headers.authorization = authorization;
  }

  const response = await fetch(url, { ...init, headers });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as SeedLotApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new SeedlotApiError(code, message, response.status);
  }
  return (await response.json()) as T;
}

/** Convert a human decimal quantity in `unit` to the contract's scaled integer. */
export function toQuantityScaled(decimal: string): number {
  const value = Number.parseFloat(decimal);
  if (!Number.isFinite(value) || value === 0) {
    throw new Error('Quantity must be a non-zero number.');
  }
  return Math.round(value * QUANTITY_SCALE);
}

export function isRetryableSeedlotError(error: unknown): boolean {
  if (error instanceof SeedlotApiError) {
    return error.status === 503 || error.code === 'transport_error';
  }
  return error instanceof TypeError;
}

export async function createSeedLotAdjustment(input: {
  seedLotDbId: string;
  quantityDecimal: string;
  unit: SeedLotAdjustmentUnit;
  adjustmentType: SeedLotAdjustmentType;
  reason: string;
}): Promise<SeedLotAdjustment> {
  const payload: CreateSeedLotAdjustment = {
    seedLotDbId: input.seedLotDbId,
    quantityScaled: toQuantityScaled(input.quantityDecimal),
    unit: input.unit,
    adjustmentType: input.adjustmentType,
    idempotencyKey: generateIdempotencyKey('seedlot-adjust'),
    reason: input.reason,
    publicId: generateUuid7(),
  };
  return request<SeedLotAdjustment>(ADJUSTMENTS_URL, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload),
  });
}

export async function listSeedLotAdjustments(
  seedLotDbId: string,
  options: { page?: number; pageSize?: number; adjustmentType?: SeedLotAdjustmentType } = {},
): Promise<SeedLotAdjustmentList> {
  const params = new URLSearchParams({ seedLotDbId });
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  if (options.adjustmentType) params.set('adjustmentType', options.adjustmentType);
  return request<SeedLotAdjustmentList>(`${ADJUSTMENTS_URL}?${params.toString()}`, {
    method: 'GET',
  });
}

export async function getSeedLotAdjustment(publicId: string): Promise<SeedLotAdjustment> {
  return request<SeedLotAdjustment>(`${ADJUSTMENTS_URL}/${publicId}`, {
    method: 'GET',
  });
}
