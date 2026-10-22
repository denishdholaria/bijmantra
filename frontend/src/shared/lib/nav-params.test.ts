import { describe, it, expect } from 'vitest';
import { readNavParam, hasNavContext } from './nav-params';

describe('readNavParam', () => {
  it('returns the trimmed value for a present key', () => {
    const params = new URLSearchParams('?subject=  01a08fef-675a-77f3-a9d3-e0062e04a9e4  ');
    expect(readNavParam(params, 'subject')).toBe('01a08fef-675a-77f3-a9d3-e0062e04a9e4');
  });

  it('returns empty string for absent or blank keys', () => {
    const params = new URLSearchParams('?subject=%20%20');
    expect(readNavParam(params, 'missing')).toBe('');
    expect(readNavParam(params, 'subject')).toBe('');
  });

  it('preserves canonical identifier bytes exactly (dashes, colons, case)', () => {
    const params = new URLSearchParams();
    params.set('code', 'TRV-T:2024.01_A');
    expect(readNavParam(params, 'code')).toBe('TRV-T:2024.01_A');
  });

  it('does not sanitize invalid values — validation downstream owns that', () => {
    const params = new URLSearchParams('?subject=not-a-uuid!!');
    expect(readNavParam(params, 'subject')).toBe('not-a-uuid!!');
  });
});

describe('hasNavContext', () => {
  it('is true when any key is present and non-blank', () => {
    expect(hasNavContext(new URLSearchParams('?unit=abc'), ['unit', 'subject'])).toBe(true);
    expect(hasNavContext(new URLSearchParams('?other=1'), ['unit', 'subject'])).toBe(false);
    expect(hasNavContext(new URLSearchParams('?unit=%20'), ['unit'])).toBe(false);
  });
});
