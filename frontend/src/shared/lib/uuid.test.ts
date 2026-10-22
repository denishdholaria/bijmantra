import { describe, expect, it } from 'vitest';

import { StableCreateIdentity, generateIdempotencyKey, generateUuid7 } from './uuid';

describe('generateUuid7', () => {
  it('produces a version 7, variant 1 UUID', () => {
    const id = generateUuid7();
    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  });

  it('does not repeat within a tight loop', () => {
    const ids = new Set(Array.from({ length: 200 }, () => generateUuid7()));
    expect(ids.size).toBe(200);
  });
});

describe('generateIdempotencyKey', () => {
  it('scopes the key to the given prefix', () => {
    expect(generateIdempotencyKey('germplasm-accession')).toMatch(/^germplasm-accession-[0-9a-f-]{36}$/);
  });
});

describe('StableCreateIdentity', () => {
  const payload = { accessionNumber: 'R01-1', genus: 'Oryza', species: 'sativa' };

  it('returns the same identity for the same scope and payload', () => {
    const identities = new StableCreateIdentity();
    const first = identities.get('germplasm-accession', payload);
    const second = identities.get('germplasm-accession', payload);
    expect(second).toEqual(first);
  });

  it('mints a distinct identity for a different payload', () => {
    const identities = new StableCreateIdentity();
    const first = identities.get('germplasm-accession', payload);
    const other = identities.get('germplasm-accession', { ...payload, accessionNumber: 'R01-2' });
    expect(other.publicId).not.toBe(first.publicId);
    expect(other.idempotencyKey).not.toBe(first.idempotencyKey);
  });

  it('mints a distinct identity for a different scope', () => {
    const identities = new StableCreateIdentity();
    const first = identities.get('germplasm-accession', payload);
    const other = identities.get('other-scope', payload);
    expect(other.publicId).not.toBe(first.publicId);
  });

  it('releases the identity on clear so the next intent is new', () => {
    const identities = new StableCreateIdentity();
    const first = identities.get('germplasm-accession', payload);
    identities.clear('germplasm-accession', payload);
    const next = identities.get('germplasm-accession', payload);
    expect(next.publicId).not.toBe(first.publicId);
    expect(next.idempotencyKey).not.toBe(first.idempotencyKey);
  });
});
