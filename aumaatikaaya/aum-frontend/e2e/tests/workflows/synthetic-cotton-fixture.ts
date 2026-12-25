import writeExcelFile from 'write-excel-file/node'

export const cotton = {
  crop: 'Cotton (Gossypium hirsutum)',
  studyCode: 'SYN-COTTON-001',
  studyName: 'Synthetic cotton plant height',
  accessions: ['SYN-COTTON-A', 'SYN-COTTON-B'],
  trait: 'Synthetic cotton plant height',
  method: 'Synthetic ruler protocol',
  methodDescription: 'At first flowering, measure each plot’s designated upright plant from the soil surface to the highest vegetative point with a ruler.',
  scale: 'Synthetic centimetre scale',
  unit: 'cm',
  code: 'PH_RULER_CM',
  label: 'Synthetic cotton plant height by ruler',
  values: ['72.5', '81.0', '76.4', '79.8', '74.2', '82.1'],
}
export const variableName = `${cotton.code} — ${cotton.label}`

const headers = ['Variable name', 'Variable label', 'Variable status', 'Institution',
  'Scientist', 'Date', 'Language', 'Crop', 'Entity', 'Attribute', 'Trait name',
  'Trait class', 'Trait description', 'Main trait abbreviation', 'Trait status',
  'Method name', 'Method class', 'Method description', 'Method Abbreviation',
  'Scale name', 'Scale Abbreviation', 'Scale class']
const row = [cotton.code, cotton.label, 'Recommended', 'Synthetic acceptance fixture',
  'Synthetic researcher', '04/07/2024', 'EN', 'Cotton', 'Plant', 'height', cotton.trait,
  'Morphological', 'Vertical plant height in a synthetic experiment.', 'PH', 'Recommended',
  cotton.method, 'Measurement', cotton.methodDescription, 'RULER',
  cotton.scale, 'CM', 'Numerical']

export async function cottonWorkbook(duplicate: boolean) {
  const rows = duplicate ? [headers, row, row] : [headers, row]
  return {
    name: duplicate ? 'synthetic-cotton-duplicate.xlsx' : 'synthetic-cotton-td52.xlsx',
    mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    buffer: await writeExcelFile(rows.map(cells => cells.map(value => ({ value }))), {
      sheet: 'Template for submission',
    }).toBuffer(),
  }
}
