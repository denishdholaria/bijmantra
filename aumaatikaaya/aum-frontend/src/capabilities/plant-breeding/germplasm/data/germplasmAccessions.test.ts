import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  GermplasmApiError,
  createGermplasmAccession,
  getGermplasmFilterValues,
  isRetryableGermplasmError,
  listGermplasmAccessions,
} from './germplasmAccessions';

const fetchMock = vi.fn();
vi.stubGlobal('fetch', fetchMock);

afterEach(() => {
  fetchMock.mockReset();
});

function okJson(body: unknown) {
  return { ok: true, status: 200, json: async () => body };
}

/** A response whose body cannot be parsed — the real proxy/edge failure shape. */
function unparseable(status: number) {
  return {
    ok: false,
    status,
    json: async () => {
      throw new SyntaxError('not json');
    },
  };
}

/** A structured error body — an intermediary that does return JSON. */
function errorJson(status: number, code: string) {
  return {
    ok: false,
    status,
    json: async () => ({ success: false, error: { code, message: code } }),
  };
}

function sentBody(index: number) {
  return JSON.parse((fetchMock.mock.calls[index][1] as RequestInit).body as string);
}

const created = (accessionNumber: string) => ({
  publicId: '01999999-0000-7000-8000-000000000001',
  accessionNumber,
  genus: 'Oryza',
  species: 'sativa',
  pedigreeRefs: [],
  replayed: false,
});

describe('listGermplasmAccessions discovery query', () => {
  it('sends search/genus/species/originCountry/page/pageSize as contract query params', async () => {
    fetchMock.mockResolvedValue(okJson({ data: [], pagination: { page: 1, pageSize: 20, total: 0 } }));

    await listGermplasmAccessions({
      search: 'MO-MP',
      genus: 'Oryza',
      species: 'sativa',
      originCountry: 'IND',
      page: 2,
      pageSize: 20,
    });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const [path, query] = url.split('?');
    expect(path).toBe('/api/v2/germplasm/accessions');
    const params = new URLSearchParams(query);
    expect(params.get('search')).toBe('MO-MP');
    expect(params.get('genus')).toBe('Oryza');
    expect(params.get('species')).toBe('sativa');
    expect(params.get('originCountry')).toBe('IND');
    expect(params.get('page')).toBe('2');
    expect(params.get('pageSize')).toBe('20');
    expect(init.method).toBe('GET');
  });

  it('omits unset filters so the cell sees null binds, not empty strings', async () => {
    fetchMock.mockResolvedValue(okJson({ data: [], pagination: { page: 1, pageSize: 50, total: 0 } }));

    await listGermplasmAccessions({});

    const [url] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/germplasm/accessions');
  });
});

describe('createGermplasmAccession identity', () => {
  it('reuses one identity when a successful response body cannot be read', async () => {
    const input = {
      accessionNumber: 'R01-ACCESSION-2',
      genus: 'Oryza',
      species: 'sativa',
    };
    const response = {
      publicId: '01999999-0000-7000-8000-000000000002',
      accessionNumber: input.accessionNumber,
      genus: input.genus,
      species: input.species,
      pedigreeRefs: [],
      replayed: false,
    };

    fetchMock.mockResolvedValueOnce({
      ok: true,
      status: 200,
      json: async () => {
        throw new SyntaxError('truncated body');
      },
    });
    fetchMock.mockResolvedValue(okJson(response));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ code: 'transport_error' });
    await createGermplasmAccession(input);

    const firstBody = JSON.parse((fetchMock.mock.calls[0][1] as RequestInit).body as string);
    const retriedBody = JSON.parse((fetchMock.mock.calls[1][1] as RequestInit).body as string);
    expect(retriedBody.publicId).toBe(firstBody.publicId);
    expect(retriedBody.idempotencyKey).toBe(firstBody.idempotencyKey);
  });

  it('reuses one identity after a transport failure and clears it after success', async () => {
    const input = {
      accessionNumber: 'R01-ACCESSION-1',
      genus: 'Oryza',
      species: 'sativa',
    };
    const response = {
      publicId: '01999999-0000-7000-8000-000000000001',
      accessionNumber: input.accessionNumber,
      genus: input.genus,
      species: input.species,
      pedigreeRefs: [],
      replayed: false,
    };

    fetchMock.mockRejectedValueOnce(new TypeError('network lost'));
    fetchMock.mockResolvedValue(okJson(response));

    await expect(createGermplasmAccession(input)).rejects.toThrow('network lost');
    await createGermplasmAccession(input);
    await createGermplasmAccession(input);

    const firstBody = JSON.parse((fetchMock.mock.calls[0][1] as RequestInit).body as string);
    const retriedBody = JSON.parse((fetchMock.mock.calls[1][1] as RequestInit).body as string);
    const nextIntentBody = JSON.parse((fetchMock.mock.calls[2][1] as RequestInit).body as string);

    expect(retriedBody.publicId).toBe(firstBody.publicId);
    expect(retriedBody.idempotencyKey).toBe(firstBody.idempotencyKey);
    expect(nextIntentBody.publicId).not.toBe(firstBody.publicId);
    expect(nextIntentBody.idempotencyKey).not.toBe(firstBody.idempotencyKey);
  });
});

/**
 * Regression coverage for the create-retry identity invariant:
 * one user create intent must keep one identity across an ambiguous transport
 * outcome, and must be released after a definitive application rejection.
 */
describe('createGermplasmAccession retry identity across ambiguous outcomes', () => {
  it('reuses one identity and one payload after a 502 from an unavailable gateway', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-502', genus: 'Oryza', species: 'sativa' };

    // A structured 502 is the case the status-based rule now covers; the
    // unreadable 502 below is what the dev proxy actually emits.
    fetchMock.mockResolvedValueOnce(errorJson(502, 'bad_gateway'));
    fetchMock.mockResolvedValueOnce(unparseable(502));
    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ status: 502 });
    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ status: 502 });
    await createGermplasmAccession(input);

    const first = sentBody(0);
    const retried = sentBody(2);
    expect(retried.publicId).toBe(first.publicId);
    expect(retried.idempotencyKey).toBe(first.idempotencyKey);
    expect(retried).toEqual(first);
  });

  it('reuses one identity after a 503 store-not-ready response', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-503', genus: 'Oryza', species: 'sativa' };

    fetchMock.mockResolvedValueOnce(errorJson(503, 'not_ready'));
    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ status: 503 });
    await createGermplasmAccession(input);

    expect(sentBody(1)).toEqual(sentBody(0));
  });

  it('reuses one identity after a fetch-level transport failure', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-FETCH', genus: 'Oryza', species: 'sativa' };

    fetchMock.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

    await expect(createGermplasmAccession(input)).rejects.toThrow('Failed to fetch');
    await createGermplasmAccession(input);

    expect(sentBody(1)).toEqual(sentBody(0));
  });

  it('clears the identity after a successful create so the next intent is new', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-SUCCESS', genus: 'Oryza', species: 'sativa' };

    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));
    await createGermplasmAccession(input);
    await createGermplasmAccession(input);

    expect(sentBody(1).publicId).not.toBe(sentBody(0).publicId);
    expect(sentBody(1).idempotencyKey).not.toBe(sentBody(0).idempotencyKey);
  });
});

describe('createGermplasmAccession clears identity after definitive rejections', () => {
  it('clears the identity after a 422 reused accession number', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-422', genus: 'Oryza', species: 'sativa' };

    fetchMock.mockResolvedValueOnce(errorJson(422, 'invalid_input'));
    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ code: 'invalid_input' });
    await createGermplasmAccession(input);

    expect(sentBody(1).publicId).not.toBe(sentBody(0).publicId);
    expect(sentBody(1).idempotencyKey).not.toBe(sentBody(0).idempotencyKey);
  });

  it('clears the identity after a 409 idempotency conflict', async () => {
    const input = { accessionNumber: 'R01-IDEMPOTENCY-409', genus: 'Oryza', species: 'sativa' };

    fetchMock.mockResolvedValueOnce(errorJson(409, 'idempotency_conflict'));
    fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ code: 'idempotency_conflict' });
    await createGermplasmAccession(input);

    expect(sentBody(1).publicId).not.toBe(sentBody(0).publicId);
    expect(sentBody(1).idempotencyKey).not.toBe(sentBody(0).idempotencyKey);
  });
});

/**
 * A definitive 4xx is authoritative on HTTP status alone. An intermediary
 * (ingress, WAF, service mesh) can answer a rejected create with an HTML or
 * empty body, so `request()` cannot read a code from it. The create outcome is
 * still definitively rejected, so the pending identity must be released and
 * the next intent must mint a new one.
 */
describe('createGermplasmAccession clears identity after an unreadable definitive 4xx', () => {
  it.each([401, 403, 404, 409, 422, 429])(
    'clears the identity after a %i whose body cannot be read',
    async (status) => {
      const input = {
        accessionNumber: `R01-UNREADABLE-${status}`,
        genus: 'Oryza',
        species: 'sativa',
      };

      fetchMock.mockResolvedValueOnce(unparseable(status));
      fetchMock.mockResolvedValue(okJson(created(input.accessionNumber)));

      await expect(createGermplasmAccession(input)).rejects.toMatchObject({ status });
      await createGermplasmAccession(input);

      expect(sentBody(1).publicId).not.toBe(sentBody(0).publicId);
      expect(sentBody(1).idempotencyKey).not.toBe(sentBody(0).idempotencyKey);
    },
  );

  it('classifies an unreadable 4xx as definitive rather than ambiguous', async () => {
    const input = {
      accessionNumber: 'R01-UNREADABLE-CLASSIFY',
      genus: 'Oryza',
      species: 'sativa',
    };

    fetchMock.mockResolvedValue(unparseable(422));

    await expect(createGermplasmAccession(input)).rejects.toMatchObject({ status: 422 });
    expect(
      isRetryableGermplasmError(
        new GermplasmApiError('transport_error', 'HTTP 422', 422),
      ),
    ).toBe(false);
  });
});

describe('isRetryableGermplasmError ambiguous-versus-definitive classification', () => {
  it.each([
    ['502 gateway unavailable (structured body)', new GermplasmApiError('bad_gateway', 'Bad Gateway', 502), true],
    ['502 gateway unavailable (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 502), true],
    ['503 store not ready', new GermplasmApiError('not_ready', 'not ready', 503), true],
    ['transport_error', new GermplasmApiError('transport_error', 'unreadable', 200), true],
    ['fetch-level TypeError', new TypeError('Failed to fetch'), true],
    ['422 invalid_input (reused number)', new GermplasmApiError('invalid_input', 'reused', 422), false],
    ['409 idempotency_conflict', new GermplasmApiError('idempotency_conflict', 'conflict', 409), false],
    ['401 unauthorized', new GermplasmApiError('unauthorized', 'no bearer', 401), false],
    ['403 tenant_scope', new GermplasmApiError('tenant_scope', 'denied', 403), false],
    ['429 rate_limited', new GermplasmApiError('rate_limited', 'budget', 429), false],
    ['404 not_found', new GermplasmApiError('not_found', 'missing', 404), false],
    ['unreadable 422 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 422), false],
    ['unreadable 409 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 409), false],
    ['unreadable 401 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 401), false],
    ['unreadable 403 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 403), false],
    ['unreadable 429 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 429), false],
    ['unreadable 400 body (transport_error fallback)', new GermplasmApiError('transport_error', 'unreadable', 400), false],
  ])('%s -> retryable=%s', (_label, error, expected) => {
    expect(isRetryableGermplasmError(error)).toBe(expected);
  });

  it('does not treat an arbitrary non-Error value as retryable', () => {
    expect(isRetryableGermplasmError(undefined)).toBe(false);
    expect(isRetryableGermplasmError('boom')).toBe(false);
  });
});

describe('getGermplasmFilterValues', () => {
  it('reads the tenant-scoped distinct value lists from the filters endpoint', async () => {
    const values = { genus: ['Oryza'], species: ['sativa'], origins: ['IND', 'PHL'], institutes: ['IRRI'] };
    fetchMock.mockResolvedValue(okJson(values));

    const result = await getGermplasmFilterValues();

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/germplasm/accessions/filters');
    expect(init.method).toBe('GET');
    expect(result).toEqual(values);
  });
});
