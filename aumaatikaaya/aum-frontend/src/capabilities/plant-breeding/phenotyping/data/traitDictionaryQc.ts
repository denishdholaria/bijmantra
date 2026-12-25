/**
 * Read-only Crop Ontology Trait Dictionary 5.2 quality preview.
 * Guidance source: CO Guidelines v2.2 (2024), tables 14-18, and
 * inspected v5.2 Test settings. Never executes macros or writes to an API.
 */
export type Cell = string | number | boolean | Date | null | undefined;
export interface Finding {
  row: number;
  column: string;
  rule: 'RequiredValues' | 'UniqueValues' | 'GroupConsistency' | 'NonStandardValues'
    | 'TrimFormat' | 'CategoryPairs' | 'NameFormat' | 'TermIdentifier'
    | 'LanguageConsistency' | 'Structure';
  severity: 'error' | 'warning';
  message: string;
}
export interface Report {
  status: 'invalid_template' | 'needs_correction' | 'ready_for_review';
  inspectedRows: number;
  errors: number;
  warnings: number;
  findings: Finding[];
  truncatedFindings: boolean;
}
const REQUIRED = [
  'Variable name', 'Variable label', 'Variable status', 'Institution',
  'Scientist', 'Date', 'Language', 'Crop', 'Entity', 'Attribute',
  'Trait name', 'Trait class', 'Trait description', 'Main trait abbreviation',
  'Trait status', 'Method name', 'Method class', 'Method description',
  'Method Abbreviation', 'Scale name', 'Scale Abbreviation', 'Scale class',
];
const TRAITS = ['Morphological', 'Phenological', 'Agronomic', 'Physiological',
  'Abiotic stress', 'Biotic stress', 'Biochemical', 'Quality', 'Fertility'];
export const METHOD_CLASSES = ['Measurement', 'Counting', 'Estimation',
  'Comparative ranking', 'Computation', 'Prediction', 'Description', 'Classification'];
const SCALES = ['Numerical', 'Nominal', 'Ordinal', 'Text', 'Code', 'Date', 'Duration'];
const ID = /^CO_[0-9]{3}:[0-9]{7}$/;
const STATUS = /^(Recommended|Obsolete|Legacy|Obsolete\/legacy|Standard(?:\s+.+)?)$/i;
const MAX_ROWS = 20000;
const MAX_FINDINGS = 1000;
function stringify(value: Cell): string {
  if (value === null || value === undefined) return '';
  if (value instanceof Date) return Number.isFinite(value.getTime()) ? value.toISOString() : '';
  return String(value);
}
function clean(value: Cell): string { return stringify(value).trim(); }
function dateValid(value: Cell): boolean {
  if (value instanceof Date) return Number.isFinite(value.getTime());
  // Official TD version 5.2 workbook dates can be raw Excel serial days.
  // Some readers convert these to Date; others return the serial number.
  if (typeof value === 'number') return Number.isInteger(value) && value >= 61 && value <= 90000;
  if (typeof value === 'string' && /^\d{4,5}$/.test(value.trim())) {
    const serial = Number(value.trim());
    return Number.isInteger(serial) && serial >= 61 && serial <= 90000;
  }
  const raw = clean(value);
  if (!/^\d\d[\/-]\d\d[\/-]\d{4}$/.test(raw)) return false;
  const [day, month, year] = raw.split(/[\/-]/).map(Number);
  const parsed = new Date(Date.UTC(year, month - 1, day));
  return parsed.getUTCDate() === day && parsed.getUTCMonth() === month - 1 && parsed.getUTCFullYear() === year;
}
export function validateTraitDictionary(rows: Cell[][]): Report {
  const findings: Finding[] = [];
  let errors = 0, warnings = 0, inspectedRows = 0, truncatedFindings = false;
  const issue = (row: number, column: string, rule: Finding['rule'], severity: Finding['severity'], message: string) => {
    if (severity === 'error') errors++; else warnings++;
    if (findings.length < MAX_FINDINGS) findings.push({row, column, rule, severity, message});
    else truncatedFindings = true;
  };
  const finish = (status: Report['status']): Report => ({status, inspectedRows, errors, warnings, findings, truncatedFindings});
  if (!Array.isArray(rows) || !Array.isArray(rows[0])) {
    issue(1, '', 'Structure', 'error', 'Missing Template for submission sheet.');
    return finish('invalid_template');
  }
  const headers = rows[0].map(clean);
  const index = new Map<string, number>();
  headers.forEach((name, at) => {
    if (!name) return;
    if (index.has(name)) issue(1, name, 'Structure', 'error', 'Repeated header.');
    else index.set(name, at);
  });
  const missing = REQUIRED.filter(name => !index.has(name));
  missing.forEach(name => issue(1, name, 'Structure', 'error', 'Missing required header.'));
  if (missing.length || errors) return finish('invalid_template');
  const get = (row: Cell[], name: string): Cell => {
    const at = index.get(name);
    return at === undefined ? null : row[at];
  };
  const seenVariables = new Map<string, Map<string, number>>();
  const repeatedTerms = new Map<string, Map<string, { row: number; signature: string }>>();
  const groups = [
    ['Trait name', ['Trait ID', 'Entity', 'Attribute', 'Trait name', 'Trait class', 'Trait description',
      'Trait synonyms', 'Main trait abbreviation', 'Alternative trait abbreviations', 'Trait status', 'Trait Xref']],
    ['Trait ID', ['Trait ID', 'Entity', 'Attribute', 'Trait name', 'Trait class', 'Trait description',
      'Main trait abbreviation', 'Trait status', 'Trait Xref']],
    ['Method name', ['Method ID', 'Method name', 'Method class', 'Method description',
      'Method Abbreviation', 'Formula', 'Method reference']],
    ['Method ID', ['Method ID', 'Method name', 'Method class', 'Method description',
      'Method Abbreviation', 'Formula', 'Method reference']],
    ['Scale name', ['Scale ID', 'Scale name', 'Scale Abbreviation', 'Scale class', 'Scale Xref']],
    ['Scale ID', ['Scale ID', 'Scale name', 'Scale Abbreviation', 'Scale class', 'Scale Xref']],
  ] as [string, string[]][];
  const languages = new Set<string>();
  const categoryHeaders = headers.filter(h => /^Cat \d+ code$/.test(h));
  for (let i = 1; i < Math.min(rows.length, MAX_ROWS + 1); i++) {
    const row = rows[i] || [];
    if (['Variable name', 'Variable label', 'Trait name', 'Method name', 'Scale name']
      .every(name => !clean(get(row, name)))) continue;
    inspectedRows++;
    for (const name of REQUIRED) {
      if (!clean(get(row, name))) issue(i+1, name, 'RequiredValues', 'error', 'Required by the 2024 guidelines.');
    }
    for (const name of ['Variable name', 'Variable label']) {
      const key = clean(get(row, name));
      if (!key) continue;
      const seen = seenVariables.get(name) || new Map();
      const first = seen.get(key);
      if (first !== undefined) issue(i+1, name, 'UniqueValues', 'error', 'Duplicate from row ' + first + '.');
      else seen.set(key, i+1);
      seenVariables.set(name, seen);
    }
    for (const [keyName, columns] of groups) {
      const key = clean(get(row, keyName));
      if (!key) continue;
      const seen = repeatedTerms.get(keyName) || new Map();
      const includesCategories = keyName.startsWith('Scale');
      const signature = JSON.stringify([...columns,
        ...(includesCategories ? categoryHeaders.flatMap(c => [c, c.replace(' code', ' description')]) : [])]
        .map(name => stringify(get(row, name))));
      const previous = seen.get(key);
      if (previous && previous.signature !== signature) {
        issue(i+1, keyName, 'GroupConsistency', 'error', 'Properties differ from row ' + previous.row + '.');
      } else if (!previous) seen.set(key, {row: i+1, signature});
      repeatedTerms.set(keyName, seen);
    }
    const method = clean(get(row, 'Method class'));
    if (method && !METHOD_CLASSES.includes(method)) {
      issue(i+1, 'Method class', 'NonStandardValues', 'error', 'Not a 2024 method class.');
    }
    const trait = clean(get(row, 'Trait class'));
    if (trait && !TRAITS.includes(trait.split('/')[0])) {
      issue(i+1, 'Trait class', 'NonStandardValues', 'error', 'Not a supported trait class.');
    }
    const scale = clean(get(row, 'Scale class'));
    if (scale && !SCALES.includes(scale)) {
      issue(i+1, 'Scale class', 'NonStandardValues', 'error', 'Not a supported scale class.');
    }
    for (const name of ['Variable status', 'Trait status']) {
      const status = clean(get(row, name));
      if (status && !STATUS.test(status)) issue(i+1, name, 'NonStandardValues', 'error', 'Unknown status.');
    }
    for (const name of ['Variable ID', 'Trait ID', 'Method ID', 'Scale ID']) {
      const id = clean(get(row, name));
      if (id && !ID.test(id)) issue(i+1, name, 'TermIdentifier', 'error', 'Expected CO_NNN:NNNNNNN or blank for a new term.');
    }
    const variableName = clean(get(row, 'Variable name'));
    if (variableName) {
      const components = ['Main trait abbreviation', 'Method Abbreviation', 'Scale Abbreviation'].map(n => clean(get(row, n)));
      if (components.every(Boolean) && components.join('_') !== variableName) {
        issue(i+1, 'Variable name', 'NameFormat', 'warning', 'Name differs from trait_method_scale abbreviations.');
      }
      if (!/^[A-Za-z][A-Za-z0-9]*_[A-Za-z][A-Za-z0-9]*_[^\s_]+$/.test(variableName)) {
        issue(i+1, 'Variable name', 'NameFormat', 'warning', 'Use three space-free abbreviations separated by underscores.');
      }
    }
    const date = get(row, 'Date');
    if (clean(date) && !dateValid(date)) issue(i+1, 'Date', 'NonStandardValues', 'warning', 'Expected a date or dd/mm/yyyy.');
    const language = clean(get(row, 'Language')).toUpperCase();
    if (language) languages.add(language);
    let categories = 0;
    for (const codeHeader of categoryHeaders) {
      const code = clean(get(row, codeHeader));
      const label = clean(get(row, codeHeader.replace(' code', ' description')));
      if (code || label) categories++;
      if (Boolean(code) !== Boolean(label)) {
        issue(i+1, codeHeader, 'CategoryPairs', 'error', 'Category code and description must be paired.');
      }
    }
    if ((scale === 'Nominal' || scale === 'Ordinal') && categories === 0) {
      issue(i+1, 'Scale class', 'CategoryPairs', 'error', 'Nominal/ordinal scale requires categories.');
    }
    for (const name of headers) {
      if (!name) continue;
      const v = get(row, name);
      if (typeof v === 'string' && v && v !== v.trim()) {
        issue(i+1, name, 'TrimFormat', 'warning', 'Leading or trailing whitespace.');
      }
    }
  }
  if (inspectedRows === 0) issue(1, 'Variable name', 'RequiredValues', 'error', 'No populated variable rows to inspect.');
  if (languages.size > 1) issue(1, 'Language', 'LanguageConsistency', 'error', 'Only one language per dictionary.');
  if (rows.length > MAX_ROWS + 1) issue(MAX_ROWS + 1, '', 'Structure', 'warning', 'Only first 20,000 rows inspected.');
  return finish(errors ? 'needs_correction' : 'ready_for_review');
}
