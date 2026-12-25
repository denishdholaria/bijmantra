import { describe, expect, it } from 'vitest';
import { candidateFromTDRow, readTDVariableCandidate } from './traitDictionaryCandidate';

const headers = ['Variable name', 'Variable label', 'Trait name', 'Method name',
  'Scale name', 'Method class', 'Scale class', 'Growth stage'];
const cells = ['PH_M_cm', 'Plant height in centimetres', 'Plant height',
  'Height ruler measurement', 'cm', 'Measurement', 'Numerical', 'Flowering'];

describe('Trait Dictionary candidate handoff', () => {
  it('keeps source meaning and correct worksheet row without assigning local IDs', () => {
    expect(candidateFromTDRow(headers, cells, 2)).toEqual({
      origin: 'td52-variable-candidate', row: 2, code: 'PH_M_cm',
      name: 'Plant height in centimetres', traitName: 'Plant height',
      methodName: 'Height ruler measurement', scaleName: 'cm',
      methodClass: 'Measurement', scaleClass: 'Numerical', growthStage: 'Flowering',
    });
  });

  it('does not invent content when required source columns are absent', () => {
    expect(candidateFromTDRow(['Variable name', 'Trait name'], ['PH_M_cm', 'Height'], 2)).toBeNull();
  });

  it('refuses unsafe or oversized locally registered codes', () => {
    expect(candidateFromTDRow(headers, ['=INJECT()', ...cells.slice(1)], 2)).toBeNull();
    expect(candidateFromTDRow(headers, ['Z'.repeat(129), ...cells.slice(1)], 2)).toBeNull();
  });

  it('rejects arbitrary or forged navigation state', () => {
    expect(readTDVariableCandidate(null)).toBeNull();
    expect(readTDVariableCandidate({ origin: 'td52-variable-candidate', code: 'ABC' })).toBeNull();
    expect(readTDVariableCandidate({ ...candidateFromTDRow(headers, cells, 2), row: -2 })).toBeNull();
    expect(readTDVariableCandidate({ ...candidateFromTDRow(headers, cells, 2), name: '<a>'.repeat(300) })).toBeNull();
    expect(readTDVariableCandidate({ ...candidateFromTDRow(headers, cells, 2), methodName: '' })).toBeNull();
  });

  it('retains zero database identifiers, authorizations, or publication assertions', () => {
    const value = candidateFromTDRow(headers, cells, 4);
    expect(value).not.toHaveProperty('traitId');
    expect(value).not.toHaveProperty('methodId');
    expect(value).not.toHaveProperty('scaleId');
    expect(value).not.toHaveProperty('status');
    expect(value).not.toHaveProperty('scientificallyApproved');
  });
});
