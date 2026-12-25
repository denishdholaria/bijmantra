/**
 * TrialService Unit Tests
 * Basic tests for trial service
 */

import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiClientCore } from '@/lib/api/core/client';
import { TrialService, trialService } from './trialService';
import type { TrialFormData } from './types';

function stubJsonFetch(payload: unknown, status = 200): void {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () =>
      new Response(JSON.stringify(payload), {
        status,
        headers: { 'Content-Type': 'application/json' },
      }),
    ),
  );
}

describe('TrialService', () => {
  it('should have createTrial method', () => {
    expect(typeof trialService.createTrial).toBe('function');
  });

  it('should have getTrial method', () => {
    expect(typeof trialService.getTrial).toBe('function');
  });

  it('should have getTrials method', () => {
    expect(typeof trialService.getTrials).toBe('function');
  });
});

describe('TrialService request contract (capability-owned, ApiClientCore)', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  it('createTrial saves the form fields through the application REST API', async () => {
    stubJsonFetch({
      id: 'T1', name: 'Trial 1', description: 'Measure yield', program_id: 'P1',
      start_date: '2026-11-20', active: true,
    });
    const service = new TrialService(new ApiClientCore(''));
    const data: TrialFormData = {
      trialName: '  Trial 1  ', trialDescription: 'Measure yield', programDbId: 'P1',
      startDate: '2026-11-20', endDate: '', active: true,
    };

    const created = await service.createTrial(data);

    expect(created).toMatchObject({
      trialDbId: 'T1', trialName: 'Trial 1', trialDescription: 'Measure yield',
      programDbId: 'P1', startDate: '2026-11-20', active: true,
    });
    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/core/trials');
    expect(init.method).toBe('POST');
    expect(JSON.parse(init.body as string)).toEqual({
      name: 'Trial 1', description: 'Measure yield', program_id: 'P1',
      start_date: '2026-11-20', active: true,
    });
  });

  it('getTrial GETs the trial path and unwraps result', async () => {
    stubJsonFetch({ result: { trialDbId: 'T7', trialName: 'Trial 7' }, metadata: {} });
    const service = new TrialService(new ApiClientCore(''));

    const trial = await service.getTrial('T7');

    expect(trial).toEqual({ trialDbId: 'T7', trialName: 'Trial 7' });
    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/brapi/v2/trials/T7');
    expect(init.method).toBe('GET');
  });

  it('getTrials GETs the paginated list path with capability defaults', async () => {
    stubJsonFetch({ result: { data: [] }, metadata: {} });
    const service = new TrialService(new ApiClientCore(''));

    await service.getTrials();

    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/brapi/v2/trials?page=0&pageSize=20');
    expect(init.method).toBe('GET');
  });
});

describe('Trial public read contract (capability boundary)', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  it('exposes the capability-owned read service through the public boundary', async () => {
    // Same specifier external consumers use — proves the public boundary,
    // not a relative test-only path.
    const { trialService: publicTrialService } = await import('@/capabilities/plant-breeding/trials');
    expect(publicTrialService).toBe(trialService);

    stubJsonFetch({ result: { data: [{ trialDbId: 'T1', trialName: 'Trial 1' }] }, metadata: {} });
    const response = await publicTrialService.getTrials(0, 5);

    const [url] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/brapi/v2/trials?page=0&pageSize=5');
    expect(response.result.data).toHaveLength(1);
  });
});
