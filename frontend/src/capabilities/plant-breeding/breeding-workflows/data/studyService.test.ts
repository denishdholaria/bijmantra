/**
 * StudyService contract tests — capability-owned Study reads + create.
 *
 * Ownership: capabilities/plant-breeding/breeding-workflows/data
 * Transport: ApiClientCore. Speaks the trial/study cell contract
 * (`/api/v2/trials/studies`): idempotent create, 1-based paginated list,
 * unwrapped entity read. The cell registry is append-only — no update or
 * delete tests by design.
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiClientCore } from '@/lib/api/core/client';
import { StudyService, studyService } from './studyService';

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

describe('StudyService', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  it('exposes getStudies, getStudy, and createStudy', () => {
    expect(typeof studyService.getStudies).toBe('function');
    expect(typeof studyService.getStudy).toBe('function');
    expect(typeof studyService.createStudy).toBe('function');
  });

  it('getStudies GETs the cell list path translating the 0-based consumer page to the 1-based cell page', async () => {
    stubJsonFetch({ data: [], pagination: { page: 1, pageSize: 100, total: 0 } });
    const service = new StudyService(new ApiClientCore(''));

    const response = await service.getStudies();

    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/trials/studies?page=1&pageSize=100');
    expect(init.method).toBe('GET');
    expect(response.result.data).toEqual([]);
    expect(response.metadata.pagination.totalCount).toBe(0);
  });

  it('getStudies honors explicit pagination and maps cell records to the consumer envelope', async () => {
    stubJsonFetch({
      data: [
        {
          publicId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111',
          code: 'ST24-HYD',
          name: 'Hyderabad kharif study',
          trialId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
          locationId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
          seasonId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
          studyType: 'phenotyping',
          description: 'Multi-location screening',
          layoutRefs: ['LAYOUT-1'],
          replayed: false,
        },
      ],
      pagination: { page: 3, pageSize: 20, total: 45 },
    });
    const service = new StudyService(new ApiClientCore(''));

    const response = await service.getStudies(2, 20);

    const [url] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/trials/studies?page=3&pageSize=20');
    expect(response.metadata.pagination).toEqual({
      currentPage: 2,
      pageSize: 20,
      totalCount: 45,
      totalPages: 3,
    });
    expect(response.result.data).toEqual([
      {
        studyDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111',
        code: 'ST24-HYD',
        studyName: 'Hyderabad kharif study',
        trialDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
        locationDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
        seasonDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
        studyType: 'phenotyping',
        studyDescription: 'Multi-location screening',
        layoutRefs: ['LAYOUT-1'],
        replayed: false,
      },
    ]);
  });

  it('getStudy GETs the study path and maps the cell view to a record', async () => {
    stubJsonFetch({
      publicId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111',
      code: 'ST24-HYD',
      name: 'Hyderabad kharif study',
      trialId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
      locationId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
      seasonId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
      studyType: 'phenotyping',
      description: null,
      layoutRefs: [],
      replayed: false,
    });
    const service = new StudyService(new ApiClientCore(''));

    const study = await service.getStudy('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111');

    expect(study.studyDbId).toBe('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111');
    expect(study.studyName).toBe('Hyderabad kharif study');
    expect(study.studyType).toBe('phenotyping');
    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/trials/studies/01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111');
    expect(init.method).toBe('GET');
  });

  it('createStudy POSTs the cell register body with a minted publicId and idempotencyKey', async () => {
    stubJsonFetch({
      publicId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111',
      code: 'ST24-HYD',
      name: 'Hyderabad kharif study',
      trialId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
      locationId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
      seasonId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
      studyType: 'phenotyping',
      description: 'Multi-location screening',
      layoutRefs: ['LAYOUT-1'],
      replayed: false,
    });
    const service = new StudyService(new ApiClientCore(''));

    const created = await service.createStudy({
      code: 'ST24-HYD',
      studyName: 'Hyderabad kharif study',
      trialDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
      locationDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
      seasonDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
      studyType: 'phenotyping',
      studyDescription: 'Multi-location screening',
      layoutRefs: ['LAYOUT-1'],
    });

    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/trials/studies');
    expect(init.method).toBe('POST');
    const body = JSON.parse(init.body as string);
    expect(body.code).toBe('ST24-HYD');
    expect(body.name).toBe('Hyderabad kharif study');
    expect(body.trialId).toBe('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222');
    expect(body.locationId).toBe('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333');
    expect(body.seasonId).toBe('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444');
    expect(body.studyType).toBe('phenotyping');
    expect(body.description).toBe('Multi-location screening');
    expect(body.layoutRefs).toEqual(['LAYOUT-1']);
    expect(body.publicId).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(typeof body.idempotencyKey).toBe('string');
    expect(body.idempotencyKey.length).toBeGreaterThanOrEqual(8);
    expect(created.studyDbId).toBe('01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111');
    expect(created.code).toBe('ST24-HYD');
  });

  it('createStudy mints a stable identity for an identical retried payload', async () => {
    stubJsonFetch({
      publicId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d1111',
      code: 'ST24-HYD',
      name: 'Hyderabad kharif study',
      trialId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
      locationId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
      seasonId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
      studyType: null,
      description: null,
      layoutRefs: [],
      replayed: true,
    });
    const service = new StudyService(new ApiClientCore(''));
    const input = {
      code: 'ST24-HYD',
      studyName: 'Hyderabad kharif study',
      trialDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d2222',
      locationDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d3333',
      seasonDbId: '01964a1b-7c2a-7f6a-8b1e-2f4a9c0d4444',
    };

    await service.createStudy(input);
    await service.createStudy(input);

    const first = JSON.parse((vi.mocked(fetch).mock.calls[0] as [string, RequestInit])[1].body as string);
    const second = JSON.parse((vi.mocked(fetch).mock.calls[1] as [string, RequestInit])[1].body as string);
    expect(second.publicId).toBe(first.publicId);
    expect(second.idempotencyKey).toBe(first.idempotencyKey);
  });
});

describe('Study public read/write contract (capability boundary)', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  it('exposes the capability-owned service through the public boundary', async () => {
    // Same specifier external consumers use — proves the public boundary,
    // not a relative test-only path.
    const { studyService: publicStudyService } = await import('@/capabilities/plant-breeding/breeding-workflows');
    expect(publicStudyService).toBe(studyService);

    stubJsonFetch({ data: [{ publicId: 'S1', code: 'ST1', name: 'Study 1', trialId: 'T', locationId: 'L', seasonId: 'S', layoutRefs: [], replayed: false }], pagination: { page: 1, pageSize: 5, total: 1 } });
    const response = await publicStudyService.getStudies(0, 5);

    const [url] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/trials/studies?page=1&pageSize=5');
    expect(response.result.data).toHaveLength(1);
    expect(response.result.data[0].studyDbId).toBe('S1');
  });
});
