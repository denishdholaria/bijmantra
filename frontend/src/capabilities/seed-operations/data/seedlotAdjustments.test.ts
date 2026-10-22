import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  SeedlotApiError,
  createSeedLotAdjustment,
  listSeedLotAdjustments,
  toQuantityScaled,
} from './seedlotAdjustments';

const fetchMock = vi.fn();
vi.stubGlobal('fetch', fetchMock);

afterEach(() => {
  fetchMock.mockReset();
});

describe('toQuantityScaled', () => {
  it('scales decimal quantities to the frozen 10^6 scale', () => {
    expect(toQuantityScaled('2.5')).toBe(2_500_000);
    expect(toQuantityScaled('-12.5')).toBe(-12_500_000);
    expect(toQuantityScaled('0.000001')).toBe(1);
  });

  it('rejects non-numeric and zero quantities', () => {
    expect(() => toQuantityScaled('abc')).toThrow();
    expect(() => toQuantityScaled('0')).toThrow();
  });
});

describe('createSeedLotAdjustment', () => {
  it('posts the frozen contract payload to the boundary URL', async () => {
    fetchMock.mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({
        publicId: '018f5f31-a61b-7cc2-9f6e-6f7a8d000001',
        seedLotDbId: 'seedlot_IR64_0001',
        quantityScaled: 5_000_000,
        unit: 'g',
        adjustmentType: 'increase',
        sequence: 1,
        replayed: false,
      }),
    });

    await createSeedLotAdjustment({
      seedLotDbId: 'seedlot_IR64_0001',
      quantityDecimal: '5',
      unit: 'g',
      adjustmentType: 'increase',
      reason: 'Warehouse recount',
    });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/seed-inventory/adjustments');
    expect(init.method).toBe('POST');
    const body = JSON.parse(init.body as string);
    expect(body).toMatchObject({
      seedLotDbId: 'seedlot_IR64_0001',
      quantityScaled: 5_000_000,
      unit: 'g',
      adjustmentType: 'increase',
      reason: 'Warehouse recount',
    });
    expect(body.idempotencyKey).toBeTruthy();
    expect(body.publicId).toBeTruthy();
    const headers = init.headers as Record<string, string>;
    expect(headers['content-type']).toBe('application/json');
    expect(headers.accept).toBe('application/json');
  });

  it('surfaces the stable denial code from an error response', async () => {
    fetchMock.mockResolvedValue({
      ok: false,
      status: 409,
      json: async () => ({
        success: false,
        error: { code: 'idempotency_conflict', message: 'reused key with different payload' },
      }),
    });

    const error = await createSeedLotAdjustment({
      seedLotDbId: 'seedlot_IR64_0001',
      quantityDecimal: '5',
      unit: 'g',
      adjustmentType: 'increase',
      reason: 'Warehouse recount',
    }).catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(SeedlotApiError);
    expect((error as SeedlotApiError).code).toBe('idempotency_conflict');
    expect((error as SeedlotApiError).status).toBe(409);
  });
});

describe('listSeedLotAdjustments', () => {
  it('builds the documented query string and returns the paginated envelope', async () => {
    fetchMock.mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({ data: [], pagination: { page: 1, pageSize: 50, total: 0 } }),
    });

    const result = await listSeedLotAdjustments('seedlot_IR64_0001', {
      page: 2,
      pageSize: 10,
      adjustmentType: 'correction',
    });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe(
      '/api/v2/seed-inventory/adjustments?seedLotDbId=seedlot_IR64_0001&page=2&pageSize=10&adjustmentType=correction',
    );
    expect(init.method).toBe('GET');
    expect(result.pagination.total).toBe(0);
  });
});
