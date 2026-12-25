/**
 * A transient scientist-selected proposal from a checked Crop Ontology Trait
 * Dictionary (TD) 5.2 worksheet. Not a published identifier, ontology mapping,
 * authenticated record, or persisted draft.
 *
 * React Router location.state is intentionally used rather than a URL query or
 * browser storage, so source workbook details are not put in links or logs.
 */
export interface TDVariableCandidate {
  origin: 'td52-variable-candidate';
  row: number;
  code: string;
  name: string;
  traitName: string;
  methodName: string;
  scaleName: string;
  methodClass: string;
  scaleClass: string;
  growthStage: string;
}

// The ontology variable backend supports 1..128 length opaque local codes.
// Do not automatically allocate any official Crop Ontology IDs.
const LOCAL_CODE = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/;
const MAX_ROW = 20001;

function boundedString(value: unknown, max: number, required = true): string | null {
  if (typeof value !== 'string') return null;
  const str = value.trim();
  if (str.length > max || (required && !str)) return null;
  return str;
}

export function readTDVariableCandidate(input: unknown): TDVariableCandidate | null {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return null;
  const state = input as Record<string, unknown>;
  if (state.origin !== 'td52-variable-candidate') return null;
  if (!Number.isInteger(state.row) || (state.row as number) < 2 || (state.row as number) > MAX_ROW) return null;

  const code = boundedString(state.code, 128);
  const name = boundedString(state.name, 256);
  const traitName = boundedString(state.traitName, 256);
  const methodName = boundedString(state.methodName, 256);
  const scaleName = boundedString(state.scaleName, 256);
  const methodClass = boundedString(state.methodClass, 64);
  const scaleClass = boundedString(state.scaleClass, 64);
  const growthStage = boundedString(state.growthStage, 64, false);
  if (!code || !LOCAL_CODE.test(code) || !name || !traitName || !methodName ||
      !scaleName || !methodClass || !scaleClass || growthStage === null) return null;

  return {
    origin: 'td52-variable-candidate',
    row: state.row as number,
    code, name, traitName, methodName, scaleName, methodClass, scaleClass, growthStage,
  };
}

/**
 * The worksheet's header row and original data row are separate, to preserve
 * the official 1-indexed Excel row in review messages and local reports.
 * No fuzzy matching or registration of tenant records occurs here.
 */
export function candidateFromTDRow(headers: unknown[], cells: unknown[], row: number): TDVariableCandidate | null {
  if (!Array.isArray(headers) || !Array.isArray(cells)) return null;
  const index = new Map<string, number>();
  headers.forEach((header, column) => {
    if (typeof header === 'string' && !index.has(header.trim())) index.set(header.trim(), column);
  });
  const get = (name: string): string => {
    const at = index.get(name);
    const val = at === undefined ? undefined : cells[at];
    return val === undefined || val === null ? '' : String(val);
  };
  return readTDVariableCandidate({
    origin: 'td52-variable-candidate', row,
    code: get('Variable name'), name: get('Variable label'),
    traitName: get('Trait name'), methodName: get('Method name'),
    scaleName: get('Scale name'), methodClass: get('Method class'),
    scaleClass: get('Scale class'), growthStage: get('Growth stage'),
  });
}
