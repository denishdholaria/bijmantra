import { randomUUID } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { expect, type APIRequestContext, type Page, type TestInfo } from '@playwright/test'

type Headers = Record<string, string>

export const pilotAccessionNumber = 'EXCHANGE-001'
const nativeAccessions = '/api/v2/seed-bank/accessions'
const nativePlates = '/api/v2/genotyping/plates'
const plateName = 'Linked Plant Sciences pilot plate'

export interface LinkedPilotState {
  accession: string
  pui: string
  passportReceipt: string
  plate: string
  mapReceipt: string
  rejectedMapRequest: string
  wells: { well: string; sample: string; plot: string }[]
  outsider: string
}

export async function createLinkedPilotRecords(
  request: APIRequestContext, page: Page, info: TestInfo, headers: Headers, denied: Headers,
  accession: string, plots: string[], outsider: string,
): Promise<LinkedPilotState> {
  const pui = `urn:uuid:${randomUUID()}`
  const before = await request.get(`/brapi/v2/germplasm/${accession}`, { headers })
  expect(before.status(), 'The passport profile must hide an accession before enrichment').toBe(404)
  await page.goto('/seed-bank/accessions')
  await page.getByRole('link', { name: 'Import CSV', exact: true }).click()
  await page.getByLabel('Import mode').selectOption('enrich')
  const passportCsv = `number,name,common_crop_name,germplasm_pui\n${pilotAccessionNumber},,Rice,${pui}\n`
  await page.getByLabel('Accession CSV').setInputFiles({ name: 'passport.csv', mimeType: 'text/csv', buffer: Buffer.from(passportCsv) })
  const importResponse = page.waitForResponse(response =>
    new URL(response.url()).pathname === `${nativeAccessions}/passports/import` && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Import CSV', exact: true }).click()
  const imported = await importResponse
  expect(imported.status(), await imported.text()).toBe(201)
  const { batch_id: passportReceipt } = await imported.json()
  await expect(page.getByRole('status')).toContainText('1 passport imported.')
  await page.screenshot({ path: info.outputPath('linked-passport-import.png'), animations: 'disabled' })

  const created = await request.post(nativePlates, { headers, data: { name: plateName, plate_format: 'PLATE_96', sample_type: 'DNA' } })
  expect(created.status(), await created.text()).toBe(200)
  const { id: plate } = await created.json()
  const samples = await request.post('/brapi/v2/samples', { headers, data: plots.map((plot, index) => ({
    sampleName: `Pilot sample ${index + 1}`, sampleType: 'DNA', germplasmDbId: accession, observationUnitDbId: plot,
  })) })
  expect(samples.status(), await samples.text()).toBe(200)
  const sampleRows: { sampleDbId: string; observationUnitDbId: string }[] = (await samples.json()).result.data
  expect(sampleRows).toHaveLength(2)
  const wells = sampleRows.map(row => ({
    well: row.observationUnitDbId === plots[0] ? 'A1' : 'H12', sample: row.sampleDbId, plot: row.observationUnitDbId,
  })).sort((left, right) => left.well.localeCompare(right.well))
  expect(wells.map(row => row.plot)).toEqual(plots)

  await openPilotWells(page)
  await page.getByRole('button', { name: 'Import Plate Map', exact: true }).click()
  const csv = ['well,sample_id', ...wells.map(row => `${row.well},${row.sample}`)].join('\n') + '\n'
  const imports = `${nativePlates}/${plate}/well-imports`
  await page.getByLabel('Plate Map CSV').setInputFiles({ name: 'linked-plate-map.csv', mimeType: 'text/csv', buffer: Buffer.from(csv) })
  await page.getByRole('button', { name: 'Preview Plate Map', exact: true }).click()
  const table = page.getByRole('table', { name: 'Plate Map Preview' })
  await expect(table.getByRole('row')).toHaveCount(3)
  await table.screenshot({ path: info.outputPath('linked-plate-preview.png'), animations: 'disabled' })
  const importMap = page.waitForResponse(response => new URL(response.url()).pathname === imports && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Import 2 Wells', exact: true }).click()
  const saved = await importMap
  expect(saved.status(), await saved.text()).toBe(200)
  const { id: mapReceipt, placed } = await saved.json()
  expect(placed).toBe(2)
  await expect(page.getByText('Imported 2 wells.', { exact: true })).toBeVisible()
  expect((await request.post(imports, { headers: denied, data: { csv, request_id: randomUUID() } })).status()).toBe(404)
  const rejectedKey = randomUUID()
  const rejected = await request.post(imports, { headers, data: {
    csv: `well,sample_id\nB1,${wells[0].sample}\nH12,${wells[0].sample}\n`, request_id: rejectedKey,
  } })
  expect(rejected.status()).toBe(409)
  return { accession, pui, passportReceipt, plate, mapReceipt, rejectedMapRequest: rejectedKey, wells, outsider }
}

async function openPilotWells(page: Page) {
  await page.goto('/plates')
  await page.getByLabel('Search plates').fill(plateName)
  const openWells = page.getByRole('button', { name: 'Open Wells', exact: true })
  await expect(openWells).toHaveCount(1)
  await openWells.click()
}

export async function reconcileLinkedPilotRecords(
  request: APIRequestContext, page: Page, headers: Headers, denied: Headers,
  state: LinkedPilotState, study: string, variable: string, info: TestInfo,
) {
  async function getResult(path: string, params?: Record<string, string>) {
    const response = await request.get(`/brapi/v2/${path}`, { headers, params })
    expect(response.status(), path).toBe(200)
    return (await response.json()).result
  }
  const discovery = await getResult('serverinfo')
  for (const [service, method] of [
    ['germplasm/{germplasmDbId}', 'GET'], ['studies/{studyDbId}', 'GET'], ['observationunits', 'GET'],
    ['variables/{observationVariableDbId}', 'GET'], ['observations', 'POST'], ['plates/{plateDbId}', 'GET'], ['samples', 'GET'],
  ]) {
    expect(discovery.calls).toContainEqual(expect.objectContaining({ service, methods: expect.arrayContaining([method]), versions: ['2.1'] }))
  }
  expect(await getResult(`germplasm/${state.accession}`)).toMatchObject({
    germplasmDbId: state.accession, accessionNumber: pilotAccessionNumber, commonCropName: 'Rice', germplasmPUI: state.pui,
  })
  expect(await getResult(`studies/${study}`)).toMatchObject({ studyDbId: study, studyName: 'Fieldbook exchange study' })
  const plots = (await getResult('observationunits', { studyDbId: study })).data
  expect(plots).toHaveLength(state.wells.length)
  expect(plots).toEqual(expect.arrayContaining(state.wells.map(row => expect.objectContaining({
    observationUnitDbId: row.plot, germplasmDbId: state.accession, studyDbId: study,
  }))))
  expect(await getResult(`variables/${variable}`)).toMatchObject({
    observationVariableDbId: variable, observationVariableName: 'Plant height', scale: { units: 'cm', dataType: 'Numerical' },
  })
  expect(await getResult(`plates/${state.plate}`)).toMatchObject({ plateDbId: state.plate, plateName })
  const samples = (await getResult('samples', { plateDbId: state.plate })).data
  expect(samples).toHaveLength(state.wells.length)
  expect(samples).toEqual(expect.arrayContaining(state.wells.map(row => expect.objectContaining({
    observationUnitDbId: row.plot, sampleDbId: row.sample, germplasmDbId: state.accession, plateDbId: state.plate, well: row.well,
  }))))
  for (const path of [
    `/brapi/v2/germplasm/${state.accession}`, `/brapi/v2/studies/${study}`, `/brapi/v2/observationunits/${state.wells[0].plot}`,
    `/brapi/v2/variables/${variable}`, `/brapi/v2/samples/${state.wells[0].sample}`, `/brapi/v2/plates/${state.plate}`,
    `${nativePlates}/${state.plate}/well-map.csv`,
  ]) {
    expect((await request.get(path, { headers: denied })).status(), path).toBe(404)
  }
  await openPilotWells(page)
  for (const row of state.wells) await expect(page.getByRole('button', { name: `Well ${row.well} occupied`, exact: true })).toBeVisible()
  const download = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export Plate Map CSV', exact: true }).click()
  const csv = await download
  await csv.saveAs(info.outputPath('linked-plate-map.csv'))
  expect((await readFile(info.outputPath('linked-plate-map.csv'), 'utf8')).trim().split(/\r?\n/)).toEqual([
    'well,sample_id,accession_id,revision', ...state.wells.map(row => `${row.well},${row.sample},${state.accession},0`),
  ])
  await expect(page.getByRole('button', { name: 'Well B1 empty', exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('linked-plate-readback.png'), animations: 'disabled' })
}
