import { afterEach, describe, expect, it, vi } from 'vitest';

import { submitScientificJob } from './computeJobs';

const fetchMock = vi.fn();
vi.stubGlobal('fetch', fetchMock);

afterEach(() => {
  fetchMock.mockReset();
});

function okJob(overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    status: 200,
    json: async () => ({
      publicId: '01999999-0000-7000-8000-000000000001',
      code: 'job-abc',
      method: 'motif-scan',
      kernelVersion: 'sequence-1',
      inputsDigest: '0'.repeat(64),
      inputs: {},
      result: { hits: [] },
      sourceRefs: [],
      assumptions: 'test',
      tolerance: 'rel 1e-9 abs 1e-12',
      replayed: false,
      ...overrides,
    }),
  };
}

const MOTIF = {
  kind: 'motif-scan',
  genome: 'ACGTACGT',
  motif: 'CGT',
};

describe('submitScientificJob retry identity', () => {
  it('derives the same code and idempotency key for identical intents', async () => {
    fetchMock.mockResolvedValue(okJob());

    await submitScientificJob({ method: 'motif-scan', inputs: { ...MOTIF } });
    await submitScientificJob({ method: 'motif-scan', inputs: { ...MOTIF } });

    const first = JSON.parse(fetchMock.mock.calls[0][1].body as string);
    const second = JSON.parse(fetchMock.mock.calls[1][1].body as string);
    expect(second.code).toBe(first.code);
    expect(second.idempotencyKey).toBe(first.idempotencyKey);
    expect(first.code).toMatch(/^job-[0-9a-f]{12}$/);
  });

  it('derives distinct identity for distinct inputs', async () => {
    fetchMock.mockResolvedValue(okJob());

    await submitScientificJob({ method: 'motif-scan', inputs: { ...MOTIF } });
    await submitScientificJob({
      method: 'motif-scan',
      inputs: { ...MOTIF, motif: 'AAA' },
    });

    const first = JSON.parse(fetchMock.mock.calls[0][1].body as string);
    const second = JSON.parse(fetchMock.mock.calls[1][1].body as string);
    expect(second.code).not.toBe(first.code);
    expect(second.idempotencyKey).not.toBe(first.idempotencyKey);
  });

  it('honors explicit caller code and key overrides', async () => {
    fetchMock.mockResolvedValue(okJob());

    await submitScientificJob({
      method: 'motif-scan',
      inputs: { ...MOTIF },
      code: 'CURATOR-1',
      idempotencyKey: 'retry-key-1',
    });

    const body = JSON.parse(fetchMock.mock.calls[0][1].body as string);
    expect(body.code).toBe('CURATOR-1');
    expect(body.idempotencyKey).toBe('retry-key-1');
  });

  it('surfaces denial codes from the stable envelope', async () => {
    fetchMock.mockResolvedValue({
      ok: false,
      status: 422,
      json: async () => ({
        success: false,
        error: { code: 'invalid_input', message: 'invalid_input' },
      }),
    });

    await expect(
      submitScientificJob({ method: 'motif-scan', inputs: { ...MOTIF } }),
    ).rejects.toMatchObject({ code: 'invalid_input', status: 422 });
  });
});
