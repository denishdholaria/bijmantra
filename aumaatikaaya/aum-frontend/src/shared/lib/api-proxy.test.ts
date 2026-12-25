import { describe, expect, it } from 'vitest';

import rustApiProxy from './api-proxy.json';

type ProxyRule = {
  prefix: string;
  context: string;
  target: string;
};

const rules = rustApiProxy as ProxyRule[];
const targetFor = (url: string) =>
  rules.find(rule => new RegExp(rule.context).test(url))?.target;

describe('Rust API proxy ownership', () => {
  it.each([
    ['/api/v2/seed-inventory/adjustments', 'http://localhost:8080'],
    ['/api/v2/seed-inventory/adjustments/0199?page=1', 'http://localhost:8080'],
    ['/api/v2/reevu/answers', 'http://localhost:8081'],
    ['/api/v2/germplasm/accessions?page=1', 'http://localhost:8082'],
    ['/api/v2/germplasm/accessions/by-number/ACC-1', 'http://localhost:8082'],
    ['/api/v2/ontology/variables/0199', 'http://localhost:8083'],
    ['/api/v2/ontology/traits', 'http://localhost:8083'],
    ['/api/v2/ontology/scales', 'http://localhost:8083'],
    ['/api/v2/ontology/methods', 'http://localhost:8083'],
    ['/api/v2/trials/programs', 'http://localhost:8084'],
    ['/api/v2/trials/locations', 'http://localhost:8084'],
    ['/api/v2/trials/seasons', 'http://localhost:8084'],
    ['/api/v2/trials/trials', 'http://localhost:8084'],
    ['/api/v2/trials/studies?trialCode=T1', 'http://localhost:8084'],
    ['/api/v2/phenotype/observations/0199', 'http://localhost:8085'],
    ['/api/v2/phenotype/units', 'http://localhost:8085'],
    ['/api/v2/compute/jobs/by-code/J1', 'http://localhost:8086'],
    ['/api/v2/breeding/selections/0199', 'http://localhost:8087'],
    ['/api/v2/breeding/projects', 'http://localhost:8087'],
    ['/api/v2/breeding/crosses', 'http://localhost:8087'],
    ['/api/v2/breeding/pedigree-lineage', 'http://localhost:8087'],
    ['/api/v2/research/promotions', 'http://localhost:8088'],
    ['/api/v2/polyglot/jobs/0199', 'http://localhost:8089'],
  ])('routes %s only to %s', (path, target) => {
    expect(targetFor(path)).toBe(target);
  });

  it.each([
    '/api/v2/germplasm-search',
    '/api/v2/germplasm-comparison/compare',
    '/api/v2/phenotype-comparison/compare',
    '/api/v2/phenotype/stats',
    '/api/v2/breeding-value/estimate-from-db',
    '/api/v2/breeding-pipeline/P1',
    '/api/v2/seed-inventory/lots',
    '/api/v2/seed-inventory/viability/L1',
  ])('does not let a Rust context mask %s', path => {
    expect(targetFor(path)).toBeUndefined();
  });

  it('keeps all 21 implemented resource contexts exact and path-bounded', () => {
    expect(rules).toHaveLength(21);
    for (const rule of rules) {
      expect(rule.prefix).toMatch(/^\/api\/v2\/[a-z0-9-]+(?:\/[a-z0-9-]+)+$/);
      expect(rule.context).toBe(`^${rule.prefix}(?:[/?#]|$)`);
      expect(new RegExp(rule.context).test(`${rule.prefix}/child?page=1`)).toBe(true);
      expect(new RegExp(rule.context).test(`${rule.prefix}-other`)).toBe(false);
      expect(new URL(rule.target).protocol).toBe('http:');
    }
  });
});
