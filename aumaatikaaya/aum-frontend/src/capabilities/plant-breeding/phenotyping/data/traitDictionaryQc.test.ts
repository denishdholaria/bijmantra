import { describe, expect, it } from 'vitest';
import { METHOD_CLASSES, validateTraitDictionary, type Cell } from './traitDictionaryQc';

const HEADERS = [
  'Variable ID', 'Variable name', 'Variable label', 'Variable status',
  'Institution', 'Scientist', 'Date', 'Language', 'Crop',
  'Trait ID', 'Entity', 'Attribute', 'Trait name', 'Trait class',
  'Trait description', 'Main trait abbreviation', 'Trait status',
  'Method ID', 'Method name', 'Method class', 'Method description',
  'Method Abbreviation', 'Scale ID', 'Scale name', 'Scale Abbreviation',
  'Scale class', 'Cat 1 code', 'Cat 1 description',
] as const;

function record(changes: Record<string, Cell> = {}): Cell[] {
  const values: Record<string, Cell> = {
    'Variable name': 'PH_M_cm',
    'Variable label': 'Plant height in centimetres',
    'Variable status': 'Recommended',
    Institution: 'Research institute',
    Scientist: 'Test Scientist',
    Date: new Date('2024-07-04T00:00:00Z'),
    Language: 'EN',
    Crop: 'Cotton',
    Entity: 'Plant',
    Attribute: 'height',
    'Trait name': 'Plant height',
    'Trait class': 'Morphological',
    'Trait description': 'Distance from ground to the plant apex.',
    'Main trait abbreviation': 'PH',
    'Trait status': 'Recommended',
    'Method name': 'Plant height measurement',
    'Method class': 'Measurement',
    'Method description': 'Measure height with a ruler.',
    'Method Abbreviation': 'M',
    'Scale name': 'cm',
    'Scale Abbreviation': 'cm',
    'Scale class': 'Numerical',
    ...changes,
  };
  return HEADERS.map(header => values[header] ?? null);
}
const validate = (...records: Cell[][]) => validateTraitDictionary([Array.from(HEADERS), ...records]);

describe('Crop Ontology TD v5.2 browser quality preview', () => {
  it('accepts a complete candidate with unallocated identifiers', () => {
    const result = validate(record());
    expect(result.status).toBe('ready_for_review');
    expect(result.inspectedRows).toBe(1);
    expect(result.errors).toBe(0);
    expect(result.warnings).toBe(0);
  });

  it.each(METHOD_CLASSES)('accepts the 2024 method class %s', method => {
    expect(validate(record({'Method class': method})).errors).toBe(0);
  });

  it('flags duplicate variable names and labels, but does not conflate distinct method identities', () => {
    const result = validate(record(), record({'Method name': 'New method', 'Method Abbreviation': 'N'}));
    expect(result.findings.filter(f => f.rule === 'UniqueValues')).toHaveLength(2);
    expect(result.status).toBe('needs_correction');
  });

  it('checks identity consistency of reused traits without assuming equivalence', () => {
    const result = validate(record(), record({
      'Variable name': 'PH_C_cm', 'Variable label': 'Plant height counted',
      'Trait description': 'Changed definition',
      'Method name': 'Count', 'Method Abbreviation': 'C',
    }));
    expect(result.findings.some(f => f.rule === 'GroupConsistency' && f.column === 'Trait name')).toBe(true);
  });

  it('supports measured category code zero and requires matching descriptions', () => {
    const valid = validate(record({
      'Scale name': 'Binary', 'Scale Abbreviation': 'Binary', 'Scale class': 'Nominal',
      'Variable name': 'PH_M_Binary', 'Cat 1 code': 0, 'Cat 1 description': 'Absent',
    }));
    expect(valid.errors).toBe(0);
    const invalid = validate(record({'Scale class': 'Ordinal'}));
    expect(invalid.findings.some(f => f.rule === 'CategoryPairs')).toBe(true);
  });

  it('reports missing required traits, methods and scales with spreadsheet row and column', () => {
    const result = validate(record({'Method description': '', 'Scale class': null}));
    expect(result.findings).toEqual(expect.arrayContaining([
      expect.objectContaining({row: 2, column: 'Method description', rule: 'RequiredValues'}),
      expect.objectContaining({row: 2, column: 'Scale class', rule: 'RequiredValues'}),
    ]));
  });

  it('requires one language per Trait Dictionary submission', () => {
    const result = validate(record(), record({
      'Variable name': 'PH_C_cm', 'Variable label': 'Counting height',
      'Method name': 'Counting method', 'Method Abbreviation': 'C',
      Language: 'FR',
    }));
    expect(result.findings.some(f => f.rule === 'LanguageConsistency')).toBe(true);
  });

  it('accepts actual Excel date serials from the uploaded v5.2 template', () => {
    const fromWorkbook = validate(record({Date: 44409}));
    const numberAsText = validate(record({Date: '44409'}));
    expect(fromWorkbook.errors).toBe(0);
    expect(fromWorkbook.findings.filter(f => f.column === 'Date')).toHaveLength(0);
    expect(numberAsText.findings.filter(f => f.column === 'Date')).toHaveLength(0);
  });

  it('detects whitespace in the source instead of silently trimming it', () => {
    const result = validate(record({'Trait name': ' Plant height '}));
    expect(result.findings.some(f => f.rule === 'TrimFormat' && f.column === 'Trait name')).toBe(true);
  });

  it('flags malformed existing identifiers but permits blank new-term identifiers', () => {
    const result = validate(record({'Trait ID': 'wrong'}));
    expect(result.findings).toEqual(expect.arrayContaining([
      expect.objectContaining({rule: 'TermIdentifier', column: 'Trait ID', severity: 'error'}),
    ]));
  });

  it('keeps naming mismatch a warning, not an invented scientific error', () => {
    const result = validate(record({'Variable name': 'HEIGHT_M_cm'}));
    expect(result.errors).toBe(0);
    expect(result.findings.some(f => f.rule === 'NameFormat')).toBe(true);
  });

  it('rejects arbitrary headers instead of pretending to validate another sheet', () => {
    const result = validateTraitDictionary([['Trait', 'Method'], ['Height', 'Measurement']]);
    expect(result.status).toBe('invalid_template');
    expect(result.inspectedRows).toBe(0);
    expect(result.errors).toBeGreaterThan(0);
  });

  it('does not validate an empty template as a successful submission', () => {
    const result = validateTraitDictionary([]);
    expect(result.status).toBe('invalid_template');
  });
});
