import { createHash, randomUUID } from 'node:crypto'
import { writeFile } from 'node:fs/promises'
import { expect, type APIRequestContext, type APIResponse, type Page, type TestInfo } from '@playwright/test'
import type { LinkedPilotState } from './linked-plant-sciences-fixture'

type Headers = Record<string, string>
type WithId = { id: string }
const native = '/api/v2'
const genotype = `${native}/genotyping`
const vcfPath = `${genotype}/genotype-datasets/vcf`
const lotName = 'Extended linked seed lot'
const eventName = 'Extended plot temperature'
const datasetName = 'Extended plot-linked genotype dataset'
const assemblyPui = 'urn:fixture:extended-plant-sciences:assembly:1'
const contig = 'fixture-chr01'
const observed = '2026-11-26T09:15:00+01:00'
const variantNames = ['Linked-SNP-1', 'Linked-SNP-2', 'Linked-SNP-3', 'Linked-SNP-4']
const positions = [1, 11, 21, 1000]
const sampleLabels = ['LinkedA', 'LinkedB']
const expectedMatrix = [['0/0', '.'], ['0|1', '1|0'], ['0/.', '0/0'], ['1/1', '0/1']]

// Compare a fixed oracle with independent literal input, including phase, a partial call and the final base.
const vcf = [
  '##fileformat=VCFv4.2',
  `##reference=${assemblyPui}`,
  `##contig=<ID=${contig},length=1000>`,
  '##FORMAT=<ID=GT,Number=1,Type=String,Description="Genotype">',
  '#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tLinkedA\tLinkedB',
  'fixture-chr01\t1\tLinked-SNP-1\tA\tT\t.\tPASS\t.\tGT\t0/0\t./.',
  'fixture-chr01\t11\tLinked-SNP-2\tC\tG\t.\tPASS\t.\tGT\t0|1\t1|0',
  'fixture-chr01\t21\tLinked-SNP-3\tG\tA\t.\tPASS\t.\tGT\t0/.\t0/0',
  'fixture-chr01\t1000\tLinked-SNP-4\tT\tC\t.\tPASS\t.\tGT\t1/1\t0/1',
].join('\n') + '\n'

type Variant = { variantDbId: string; variantName: string; referenceDbId: string; start: number; end: number }
interface GenotypeReceipt {
  variant_set_id: string
  manifest_sha256: string
  source: { format: string; sha256: string }
  actor: { email: string }
  recorded_at_ms: number
}
interface FrozenManifest {
  id: string
  sha256: string
  snapshot: { version: number; plate_id: string; rows: { well: string; sample_id: string; accession_id: string; revision: number }[] }
  actor: { email: string }
  recorded_at_ms: number
}
interface ReturnReceipt {
  source_sha256: string
  manifest_sha256: string
  actor: { email: string }
  report: { matched: number; unresolved_wells: string[] }
  recorded_at_ms: number
}
export interface ExtendedPilotState {
  lot: string
  registration: RegistrationReceipt
  stock: Awaited<ReturnType<typeof recordStock>>
  zero: { lot: string; receipt: string }
  plan: string
  offspring: string
  otherParent: string
  event: string
  assembly: string
  reference: string
  dataset: string
  receipt: GenotypeReceipt
  vcfRequest: string
  variants: Variant[]
  map: string
  markers: string[]
  manifest: FrozenManifest
  firstManifestExport?: string
  savedReturn: ReturnReceipt
}

const manifests = (plate: string) => `${genotype}/plates/${plate}/submission-manifests`
const events = (study: string) => `${native}/phenotyping/studies/${study}/plot-events`
const plans = `${native}/germplasm/lineage/plans`

async function json<T>(response: APIResponse): Promise<T> {
  expect(response.status(), `${response.url()} ${await response.text()}`).toBe(200)
  return response.json()
}

function vcfPayload(assembly: string, request_id: string, linked: LinkedPilotState) {
  const sample_ids = Object.fromEntries(sampleLabels.map((label, index) => [label, linked.wells[index].sample]))
  return { request_id, reference_set_id: assembly, name: datasetName, sample_ids, vcf }
}

function returnCsv(linked: LinkedPilotState) {
  return ['well,sample_id', ...linked.wells.map(row => `${row.well},${row.sample}`)].join('\n') + '\n'
}

const movements = (lot: string) => `${native}/seed-bank/seed-lots/${lot}/movements`

const vaultPath = native + '/seed-bank/vaults'
const site = 'Synthetic linked study site'
interface RegisteredVault {
  id: string
  name: string
  location: string
  registration: { request_id: string; actor_subject: string; recorded_at_ms: number; reason: string }
}

async function registerVault(page: Page, name: string, loseResponse: boolean) {
  await page.getByRole('button', { name: 'Add Vault' }).click()
  await page.getByLabel('Vault name').fill(name)
  await page.getByLabel('Storage location').fill(site)
  const reason = 'Verified physical location for opening count'
  await page.getByLabel('Registration reason').fill(reason)
  const submit = page.getByRole('button', { name: 'Register vault' })
  const committed: RegisteredVault[] = []
  if (loseResponse) {
    await page.route('**' + vaultPath, async route => {
      if (route.request().method() !== 'POST') return route.continue()
      const result = await route.fetch()
      expect(result.status()).toBe(200)
      committed.push(await result.json())
      await route.abort()
    }, { times: 1 })
    await submit.click()
    await expect(page.getByText('Vault registration could not be confirmed.', { exact: false })).toBeVisible()
  }
  const pending = page.waitForResponse(r => new URL(r.url()).pathname === vaultPath && r.request().method() === 'POST')
  await submit.click()
  const response = await pending
  expect(response.status(), await response.text()).toBe(200)
  const saved = await response.json() as RegisteredVault
  expect(saved).toMatchObject({ name, location: site, registration: { reason, actor_issuer: 'local',
    request_id: response.request().postDataJSON().request_id } })
  expect(saved.registration.recorded_at_ms).toBeGreaterThan(0)
  if (loseResponse) expect(committed).toEqual([saved])
  await expect(page.getByRole('article', { name })).toContainText(saved.id)
  return saved
}

async function recordStock(request: APIRequestContext, headers: Headers, lot: string, page: Page) {
  await page.getByRole('link', { name: 'Manage vaults' }).click()
  await expect(page.getByText('No vaults registered in this organization.')).toBeVisible()
  const vaults = [await registerVault(page, 'Linked store A', true), await registerVault(page, 'Linked store B', false)]
  const [{ id: a }, { id: b }] = vaults
  await page.getByRole('link', { name: 'Return to seed lot' }).click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + lot)
  const path = movements(lot)
  expect(await json(await request.get(path, { headers }))).toMatchObject({ total: null, reconciliation: null })
  const inputs = [
    { kind: 'opening', quantity: '100', to_vault_id: a, stocktake_reference: 'Synthetic opening A',
      stocktake_date: '2026-12-01', reason: 'Opening count from the sealed fixture' },
    { kind: 'receipt', quantity: '5', to_vault_id: a, reason: 'Additional counted stock' },
    { kind: 'issue', quantity: '15', from_vault_id: a, reason: 'Issued to the linked study' },
    { kind: 'transfer', quantity: '10', from_vault_id: a, to_vault_id: b, reason: 'Move to second store' },
    { kind: 'correction', quantity: '2', to_vault_id: b, reason: 'Recount added two' },
    { kind: 'correction', quantity: '1', from_vault_id: b, reason: 'Final count removed one' },
  ].map(item => ({ ...item, request_id: randomUUID(), unit: 'seed' }))
  const stock = page.getByRole('region', { name: 'Stock movements' })
  const quantity = stock.getByLabel('Quantity', { exact: true })
  const submit = stock.getByRole('button', { name: 'Save movement' })
  async function saveMovement() {
    const response = page.waitForResponse(r => new URL(r.url()).pathname === path && r.request().method() === 'POST')
    await submit.click()
    return response
  }
  const receipts = []
  const expectedTotals = [100, 105, 90, 90, 92, 91]
  for (const [index, data] of inputs.entries()) {
    if (data.kind === 'opening') {
      await stock.getByLabel('Stocktake reference').fill(data.stocktake_reference!)
      await stock.getByLabel('Stocktake date').fill(data.stocktake_date!)
    } else {
      const choice = data.kind === 'correction' ? (data.from_vault_id ? 'remove' : 'add') : data.kind
      await stock.getByLabel('Movement', { exact: true }).selectOption(choice)
    }
    if (data.from_vault_id) await stock.getByLabel('Source vault').selectOption(data.from_vault_id)
    if (data.to_vault_id) await stock.getByLabel('Destination vault').selectOption(data.to_vault_id)
    await stock.getByLabel('Reason', { exact: true }).fill(data.reason)
    if (data.kind === 'issue') {
      await quantity.fill('106')
      expect((await saveMovement()).status()).toBe(409)
      await expect(stock.getByRole('alert')).toBeVisible()
      await expect(stock.getByText('Total stock 105 seed', { exact: true })).toBeVisible()
      await expect(quantity).toBeEnabled()
      await expect(stock.getByRole('button', { name: 'Retry same movement' })).toHaveCount(0)
    }
    await quantity.fill(data.quantity)
    const saved = await saveMovement()
    expect(saved.status(), await saved.text()).toBe(201)
    data.request_id = saved.request().postDataJSON().request_id
    const receipt = await saved.json()
    const { request_id, ...attributes } = data
    expect(receipt).toMatchObject({ ...attributes, id: request_id, lot_id: lot, actor: { issuer: 'local' } })
    expect(receipt.recorded_at_ms).toBeGreaterThan(0)
    await expect(stock.getByRole('status')).toContainText(receipt.id)
    await expect(stock.getByText(`Total stock ${expectedTotals[index]} seed`, { exact: true })).toBeVisible()
    await expect(stock.getByRole('row').filter({ hasText: data.reason })).toContainText(receipt.id)
    receipts.push(receipt)
  }
  return { a, b, vaults, issue: inputs[2], receipts }
}

interface RegistrationReceipt {
  request_id: string
  lot_id: string
  actor_subject: string
  recorded_at_ms: number
}

async function registerLot(page: Page, accession: string) {
  await page.goto(`/seed-bank/accessions/${accession}`)
  await page.getByRole('link', { name: 'View linked seed lots' }).click()
  const filter = '?germplasmDbId=' + accession
  await expect(page).toHaveURL(url => url.pathname + url.search === '/seed-bank/lots' + filter)
  await page.getByRole('link', { name: 'Register seed lot' }).click()
  await expect(page).toHaveURL(url => url.pathname + url.search === '/seed-bank/lots/new' + filter)
  await page.getByLabel('Lot number', { exact: true }).fill(lotName)
  await page.getByLabel('Registration reason').fill('Physical label from linked study')
  const path = `${native}/germplasm/seed-lots/registrations`
  const submit = page.getByRole('button', { name: 'Register seed lot' })
  // Lose the response after the real PostgreSQL commit, then repeat through the form.
  const committed: RegistrationReceipt[] = []
  await page.route('**' + path, async route => {
    const requestId = route.request().postDataJSON().request_id
    const response = await route.fetch()
    expect(response.status(), await response.text()).toBe(201)
    committed.push(await response.json())
    expect(committed[0].request_id).toBe(requestId)
    await route.abort()
  }, { times: 1 })
  await submit.click()
  await expect(page.getByText('Registration could not be confirmed.', { exact: false })).toBeVisible()
  const retry = page.waitForResponse(response => new URL(response.url()).pathname === path)
  await submit.click()
  const response = await retry
  expect(response.status()).toBe(201)
  const saved = await response.json() as RegistrationReceipt
  expect(response.request().postDataJSON().request_id).toBe(committed[0].request_id)
  expect(committed).toEqual([saved])
  expect(saved).toMatchObject({ accession_id: accession, lot_number: lotName, actor_issuer: 'local' })
  await expect(page).toHaveURL(url => url.pathname + url.search === '/seed-bank/lots/' + saved.lot_id + filter)
  await expect(page.getByRole('region', { name: 'Registration receipt' })).toContainText(saved.request_id)
  await expect(page.getByText('Opening stocktake required to establish a balance.')).toBeVisible()
  await expect(page.getByText(/^Total stock /)).toHaveCount(0)
  return saved
}

// A different accession keeps this verified zero independent of the study's six movements.
async function recordZero(request: APIRequestContext, headers: Headers, accession: string, vault: string) {
  const registered = await request.post(native + '/germplasm/seed-lots/registrations', { headers, data: {
    request_id: randomUUID(), accession_id: accession, lot_number: 'Extended counted zero', reason: 'Separate count fixture',
  } })
  expect(registered.status()).toBe(201)
  const lot: string = (await registered.json()).lot_id
  const receipt = randomUUID()
  const opened = await request.post(movements(lot), { headers, data: {
    request_id: receipt, kind: 'opening', quantity: '0', unit: 'seed', to_vault_id: vault,
    reason: 'Verified empty packet', stocktake_reference: 'Synthetic counted zero', stocktake_date: '2026-12-01',
  } })
  expect(opened.status()).toBe(201)
  expect(await opened.json()).toMatchObject({ id: receipt, lot_id: lot, quantity: '0' })
  return { lot, receipt }
}

export async function createExtendedPilotRecords(
  request: APIRequestContext, headers: Headers, linked: LinkedPilotState, study: string, recorder: string, page: Page,
): Promise<ExtendedPilotState> {
  const post = async <T>(path: string, data: object) => json<T>(await request.post(path, { headers, data }))
  const registration = await registerLot(page, linked.accession)
  const lot = registration.lot_id
  const stock = await recordStock(request, headers, lot, page)
  const { id: otherParent } = await post<WithId>(`${native}/seed-bank/accessions`, { number: 'M2-CROSS-PARENT' })
  const zero = await recordZero(request, headers, otherParent, stock.a)
  const { id: program } = await post<WithId>(`${native}/core/programs`, { name: 'Extended breeding program' })
  const { id: project } = await post<WithId>(`${native}/germplasm/crossing-projects`, {
    name: 'Extended crossing project', program_id: program,
  })
  const { id: plan } = await post<WithId>(plans, {
    request_id: randomUUID(), crossing_project_id: project,
    parent1_id: linked.accession, parent2_id: otherParent, method: 'BIPARENTAL',
  })
  const { offspring_id: offspring } = await post<{ offspring_id: string }>(`${plans}/${plan}/execute`, {
    request_id: randomUUID(), name: 'Extended biparental cross', offspring_number: 'M2-CROSS-OFFSPRING',
  })
  const { id: event } = await post<WithId>(events(study), {
    request_id: randomUUID(), observation_unit_id: linked.wells[0].plot, name: eventName,
    event_type: 'soil_temperature', observed_time: observed, measurement_value: '18.40', measurement_unit: '°C',
  })
  const { id: assembly } = await post<WithId>(`${genotype}/reference-sets`, {
    name: 'Extended synthetic assembly', assembly_pui: assemblyPui,
  })
  const { id: reference } = await post<WithId>(`${genotype}/references`, {
    name: contig, reference_set_id: assembly, length: 1000,
  })
  const vcfRequest = randomUUID()
  const vcfInput = vcfPayload(assembly, vcfRequest, linked)
  const preview = await post<{ manifest_sha256: string }>(`${vcfPath}/preview`, vcfInput)
  expect(preview).toMatchObject({ sample_count: 2, variant_count: 4, call_count: 7, missing_count: 1 })
  const receipt = await post<GenotypeReceipt>(vcfPath, {
    ...vcfInput, expected_manifest_sha256: preview.manifest_sha256,
  })
  const dataset = receipt.variant_set_id
  expect(receipt).toMatchObject({
    actor: { email: recorder }, source: { format: 'VCFv4.2', sha256: createHash('sha256').update(vcf).digest('hex') },
  })
  expect(receipt.recorded_at_ms).toBeGreaterThan(0)
  const variantsRead = await request.get('/brapi/v2/variants', { headers, params: { variantSetDbId: dataset } })
  const variants = (await json<{ result: { data: Variant[] } }>(variantsRead)).result.data
  expect(variants.map(row => [row.variantName, row.referenceDbId, row.start, row.end])).toEqual(
    variantNames.map((name, index) => [name, reference, positions[index] - 1, positions[index]]),
  )

  const { id: map } = await post<WithId>(`${genotype}/genome-maps/managed`, {
    name: 'Extended physical map', map_pui: 'urn:fixture:extended-plant-sciences:map:1', common_crop_name: 'Rice',
    map_type: 'Physical', unit: 'bp', reference_set_id: assembly,
    groups: [{ name: contig, reference_id: reference }],
  })
  const markers: string[] = []
  for (const [index, variant] of variants.entries()) {
    const registered = await post<WithId>(`${genotype}/genome-maps/${map}/marker-positions`, {
      variant_id: variant.variantDbId, linkage_group: contig, position: positions[index], unit: 'bp',
    })
    markers.push(registered.id)
  }
  const previewResponse = await request.get(`${manifests(linked.plate)}/preview`, { headers })
  const review = await json<{ sha256: string }>(previewResponse)
  const manifest = await post<FrozenManifest>(manifests(linked.plate), {
    request_id: randomUUID(), expected_sha256: review.sha256,
  })
  expect(manifest).toMatchObject({ actor: { email: recorder }, snapshot: {
    version: 1, plate_id: linked.plate, rows: linked.wells.map(row => ({
      well: row.well, sample_id: row.sample, accession_id: linked.accession, revision: 0,
    })),
  } })
  expect(manifest.recorded_at_ms).toBeGreaterThan(0)
  const supplement = linked.wells[1]
  await post<ReturnReceipt>(`${manifests(linked.plate)}/${manifest.id}/reconciliations`, {
    expected_sha256: manifest.sha256, csv: `well,sample_id\n${supplement.well},${supplement.sample}\n`,
  })
  const csv = returnCsv(linked)
  const savedReturn = await post<ReturnReceipt>(`${manifests(linked.plate)}/${manifest.id}/reconciliations`, {
    expected_sha256: manifest.sha256, csv,
  })
  expect(savedReturn).toMatchObject({
    source_sha256: createHash('sha256').update(csv).digest('hex'),
    manifest_sha256: manifest.sha256,
    actor: { email: recorder },
    report: { matched: 2, unresolved_wells: [], rows: linked.wells.map(row => ({
      well: row.well, sample_id: row.sample, accession_id: linked.accession, errors: [],
    })) },
  })
  expect(savedReturn.recorded_at_ms).toBeGreaterThan(0)
  return { lot, registration, stock, zero, plan, offspring, otherParent, event, assembly, reference, dataset, receipt, vcfRequest,
    variants, map, markers, manifest, savedReturn }
}

export async function verifyExtendedPilotRecords(
  request: APIRequestContext, page: Page, info: TestInfo, headers: Headers, denied: Headers,
  writer: Headers, linked: LinkedPilotState, study: string, state: ExtendedPilotState,
) {
  async function get<T>(path: string, params?: Record<string, string>) {
    return json<T>(await request.get(path, { headers, params }))
  }
  async function brapi<T>(path: string, params?: Record<string, string>) {
    return (await get<{ result: T }>(`/brapi/v2/${path}`, params)).result
  }
  const { lot, plan, offspring, otherParent, event, assembly, reference, dataset, receipt, variants,
    map, markers, manifest, savedReturn } = state
  const registrationPath = `${native}/germplasm/seed-lots/${lot}/registration`
  expect(await get(registrationPath)).toEqual(state.registration)
  const linkedLots = await brapi<{ data: { seedLotDbId: string }[] }>('seedlots', { germplasmDbId: linked.accession })
  expect(linkedLots.data.map(item => item.seedLotDbId)).toEqual([lot])
  expect(await brapi('seedlots/' + state.zero.lot)).toMatchObject({
    seedLotDbId: state.zero.lot, amount: 0, units: 'seed', contentMixture: [{ germplasmDbId: otherParent }],
  })
  expect(await get(movements(state.zero.lot))).toMatchObject({
    total: '0', unit: 'seed', movements: [{ id: state.zero.receipt, kind: 'opening', quantity: '0' }],
  })
  expect((await request.get(registrationPath, { headers: denied })).status()).toBe(404)
  const path = movements(lot)
  const { issue, receipts, a, b, vaults } = state.stock
  expect(await json(await request.get(vaultPath, { headers }))).toEqual(vaults)
  expect((await request.post(vaultPath, { headers, data: { name: 'Denied' } })).status()).toBe(403)
  for (const vault of vaults) {
    const url = vaultPath + '/' + vault.id
    expect(vault.registration.actor_subject).toBe(state.registration.actor_subject)
    expect(await json(await request.get(url, { headers }))).toEqual(vault)
    expect((await request.get(url, { headers: denied })).status()).toBe(404)
  }
  expect((await request.get(path, { headers: denied })).status()).toBe(404)
  expect((await request.post(path, { headers, data: issue })).status()).toBe(403)
  const replay = await request.post(path, { headers: writer, data: issue })
  expect(replay.status()).toBe(201)
  expect(await replay.json()).toEqual(receipts[2])
  for (const data of [{ ...issue, quantity: '16' }, { ...issue, request_id: randomUUID(), quantity: '81' }]) {
    expect((await request.post(path, { headers: writer, data })).status()).toBe(409)
  }
  const history = await request.get(path, { headers })
  expect(history.headers()['x-seed-lot-read-id']).toMatch(/^[a-f0-9-]{36}$/)
  const ledger = await json<{ movements: unknown[] }>(history)
  expect(ledger).toMatchObject({
    lot_id: lot, accession_id: linked.accession, total: '91', unit: 'seed',
    balances: [{ vault_id: a, vault_location: site, quantity: '80' }, { vault_id: b, vault_location: site, quantity: '11' }],
    reconciliation: { movement_count: 6, opening: '100', received: '5', issued: '15',
      relocated: '10', correction_in: '2', correction_out: '1', transfer_in: '0', transfer_out: '0' },
  })
  expect(ledger.movements).toEqual([...receipts].reverse())
  expect(await brapi(`seedlots/${lot}`)).toMatchObject({
    seedLotDbId: lot, seedLotName: lotName, amount: 91, units: 'seed', contentMixture: [{ germplasmDbId: linked.accession, mixturePercentage: 100 }],
  })
  expect(await get(`${native}/seed-bank/accessions/${offspring}`)).toMatchObject({ id: offspring, number: 'M2-CROSS-OFFSPRING' })
  expect(await brapi('pedigree', { germplasmDbId: offspring })).toMatchObject({
    data: [{ germplasmDbId: offspring, parents: [
      { germplasmDbId: linked.accession, parentType: 'FEMALE' }, { germplasmDbId: otherParent, parentType: 'MALE' },
    ] }],
  })
  expect(await brapi('events', { studyDbId: study, observationUnitDbId: linked.wells[0].plot })).toMatchObject({
    data: [{ eventDbId: event, observationUnitDbIds: [linked.wells[0].plot], eventDateRange: { discreteDates: [observed] },
      eventParameters: [{ value: '18.40' }] }],
  })
  expect(await brapi(`references/${reference}`)).toMatchObject({
    referenceDbId: reference, referenceSetDbId: assembly, referenceName: contig, length: 1000,
  })
  expect(await brapi(`maps/${map}`)).toMatchObject({ mapDbId: map, unit: 'bp', additionalInfo: { assemblyPUI: assemblyPui } })
  const observedMarkers = await brapi<{ data: unknown[] }>('markerpositions', { mapDbId: map })
  expect(observedMarkers.data).toHaveLength(4)
  expect(observedMarkers.data).toEqual(expect.arrayContaining(variants.map((variant, index) => expect.objectContaining({
    variantDbId: variant.variantDbId, position: positions[index],
    additionalInfo: expect.objectContaining({ markerPositionDbId: markers[index], referenceDbId: reference, unit: 'bp' }),
  }))))
  expect((await brapi<{ data: Variant[] }>('variants', { variantSetDbId: dataset })).data).toEqual(variants)

  const receiptPath = `${genotype}/genotype-datasets/${dataset}`
  expect(await get(receiptPath)).toEqual(receipt)
  const callSets = (await brapi<{ data: { callSetDbId: string; callSetName: string; sampleDbId: string }[] }>(
    'callsets', { variantSetDbId: dataset },
  )).data
  expect(callSets.map(row => [row.callSetName, row.sampleDbId])).toEqual(
    sampleLabels.map((label, index) => [label, linked.wells[index].sample]),
  )
  expect(await brapi('allelematrix', { variantSetDbId: dataset })).toMatchObject({
    variantDbIds: variants.map(variant => variant.variantDbId), callSetDbIds: callSets.map(row => row.callSetDbId),
    dataMatrices: [{ dataMatrix: expectedMatrix }],
  })
  const vcfReplay = await request.post(vcfPath, { headers: writer, data: {
    ...vcfPayload(assembly, state.vcfRequest, linked), expected_manifest_sha256: receipt.manifest_sha256,
  } })
  expect(await json<GenotypeReceipt>(vcfReplay)).toEqual(receipt)
  const manifestPath = `${manifests(linked.plate)}/${manifest.id}`
  expect(await get(manifestPath)).toEqual(manifest)
  const coveragePath = `${manifestPath}/reconciliation-coverage`
  expect(await get(coveragePath)).toEqual({ manifest_sha256: manifest.sha256, saved_files: 2,
    matched_wells: linked.wells.map(row => row.well), outstanding_wells: [] })
  const artifactPath = `${manifestPath}/snapshot.json`
  const artifact = await request.get(artifactPath, { headers })
  expect(artifact.status()).toBe(200)
  const artifactBytes = await artifact.body()
  expect(createHash('sha256').update(artifactBytes).digest('hex')).toBe(manifest.sha256)
  expect(JSON.parse(artifactBytes.toString())).toEqual(manifest.snapshot)
  const exportId = artifact.headers()['x-plate-manifest-export-id']
  expect(exportId).toMatch(/^[0-9a-f-]{36}$/)
  state.firstManifestExport ??= exportId
  await info.attach('extended-frozen-manifest.json', { body: artifactBytes, contentType: 'application/json' })
  const manifestReplay = await request.post(manifests(linked.plate), { headers: writer, data: {
    request_id: manifest.id, expected_sha256: manifest.sha256,
  } })
  expect(await json<FrozenManifest>(manifestReplay)).toEqual(manifest)
  const returnsPath = `${manifestPath}/reconciliation-preview`
  const accepted = await request.post(returnsPath, { headers, data: { expected_sha256: manifest.sha256, csv: returnCsv(linked) } })
  expect(await json(accepted)).toMatchObject({
    matched: 2, unresolved_wells: [], plate_changed: false,
    rows: linked.wells.map(row => ({ well: row.well, sample_id: row.sample, accession_id: linked.accession, errors: [] })),
  })
  const mismatch = await request.post(returnsPath, { headers, data: {
    expected_sha256: manifest.sha256, csv: `well,sample_id\nA1,${linked.wells[1].sample}\n`,
  } })
  expect(await json(mismatch)).toMatchObject({
    matched: 0, rows: [{ well: 'A1', accession_id: null, errors: ['Returned sample does not match the frozen well'] }],
  })
  const reviews = `${manifestPath}/reconciliations`
  const savedReturnPath = `${reviews}/${savedReturn.source_sha256}`
  expect(await get(savedReturnPath)).toEqual(savedReturn)
  const replayedReturn = await request.post(reviews, {
    headers: writer, data: { expected_sha256: manifest.sha256, csv: returnCsv(linked) },
  })
  expect(await json<ReturnReceipt>(replayedReturn)).toEqual(savedReturn)
  for (const path of [`/brapi/v2/seedlots/${lot}`, `${plans}/${plan}`, `/brapi/v2/references/${reference}`,
    `/brapi/v2/maps/${map}`, receiptPath, manifestPath, coveragePath, artifactPath, savedReturnPath]) {
    expect((await request.get(path, { headers: denied })).status(), path).toBe(404)
  }
  const foreignMatrix = await request.get('/brapi/v2/allelematrix', { headers: denied, params: { variantSetDbId: dataset } })
  expect(await json(foreignMatrix)).toMatchObject({ result: { variantSetDbIds: [], dataMatrices: [] } })

  await page.getByRole('button', { name: 'Submission Manifests', exact: true }).click()
  const region = page.getByRole('region', { name: 'Submission Manifests' })
  await region.getByRole('button', { name: /Open Manifest/ }).click()
  await expect(region.getByText(manifest.sha256, { exact: true })).toBeVisible()
  const frozenTable = region.getByRole('table', { name: 'Frozen Manifest' })
  await expect(frozenTable.getByRole('row')).toHaveCount(3)
  for (const row of linked.wells) await expect(frozenTable).toContainText(row.sample)
  await frozenTable.screenshot({ path: info.outputPath('extended-frozen-manifest.png'), animations: 'disabled' })
  await region.getByRole('button', { name: /Open Saved Return.*· 2 matched/ }).click()
  const returned = region.getByRole('region', { name: 'Returned identities' })
  await expect(returned.getByText('2 of 2 frozen wells matched across 2 saved files.', { exact: true })).toBeVisible()
  await expect(returned.getByText(savedReturn.source_sha256, { exact: true })).toBeVisible()
  await expect(returned.getByText(savedReturn.actor.email, { exact: true })).toBeVisible()
  await expect(returned.getByText('2 matched · 0 unresolved wells', { exact: true })).toBeVisible()
  await returned.screenshot({ path: info.outputPath('extended-saved-return.png'), animations: 'disabled' })

  await page.goto('/variantsets')
  const card = page.getByRole('region', { name: datasetName, exact: true })
  await card.getByRole('button', { name: 'Review import receipt' }).click()
  await expect(card.getByText(receipt.source.sha256, { exact: true })).toBeVisible()
  const mapping = card.getByRole('table', { name: 'Committed sample mapping' })
  await expect(mapping.getByRole('rowheader')).toHaveText(sampleLabels)
  for (const [index, sample] of linked.wells.entries()) {
    const row = mapping.getByRole('row').filter({
      has: page.getByRole('rowheader', { name: sampleLabels[index], exact: true }),
    })
    await expect(row.getByRole('link', { name: sample.sample, exact: true })).toHaveAttribute('href', `/samples/${sample.sample}`)
  }
  await mapping.screenshot({ path: info.outputPath('extended-committed-sample-mapping.png'), animations: 'disabled' })
  await card.getByRole('link', { name: 'Open allele matrix' }).click()
  const table = page.getByRole('table', { name: 'Genotype calls by variant and sample' })
  await expect(table.getByRole('columnheader')).toHaveText(['Variant', ...sampleLabels])
  for (const [index, cells] of expectedMatrix.entries()) {
    const row = table.getByRole('row').filter({ has: page.getByRole('rowheader', { name: variantNames[index], exact: true }) })
    await expect(row.getByRole('cell')).toHaveText(cells)
  }
  await table.screenshot({ path: info.outputPath('extended-allele-matrix.png'), animations: 'disabled' })
  await page.goto('/seed-bank/lots/' + state.zero.lot)
  await expect(page.getByText('Total stock 0 seed', { exact: true })).toBeVisible()
  await expect(page.getByText('Opening stocktake required to establish a balance.')).toHaveCount(0)
  await expect(page.getByRole('row').filter({ hasText: state.zero.receipt })).toHaveCount(1)
  const freshRead = page.waitForResponse(item => new URL(item.url()).pathname === path && item.request().method() === 'GET')
  await page.goto(`/seed-bank/lots/${lot}`)
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + lot)
  await expect(page.getByRole('heading', { name: lotName, exact: true })).toBeVisible()
  await expect(page.locator(`a[href="/seed-bank/accessions/${linked.accession}"]`)).toBeVisible()
  const receiptPanel = page.getByRole('region', { name: 'Registration receipt' })
  await expect(receiptPanel).toContainText(state.registration.request_id)
  await expect(receiptPanel).toContainText(state.registration.actor_subject)
  await expect(receiptPanel).toContainText(new Date(state.registration.recorded_at_ms).toISOString())
  await expect(receiptPanel).toContainText('Physical label from linked study')
  await receiptPanel.screenshot({ path: info.outputPath('extended-lot-registration.png'), animations: 'disabled' })
  const stock = page.getByRole('region', { name: 'Stock movements' })
  await expect(stock.getByText('Total stock 91 seed', { exact: true })).toBeVisible()
  const readId = await (await freshRead).headerValue('x-seed-lot-read-id')
  expect(readId).toMatch(/^[a-f0-9-]{36}$/)
  expect(readId).not.toBe(history.headers()['x-seed-lot-read-id'])
  await expect(stock.getByLabel('Stock history read receipt')).toHaveText(readId!)
  await expect(stock.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  for (const movement of state.stock.receipts) {
    const row = stock.getByRole('row').filter({ hasText: movement.id })
    await expect(row).toContainText(movement.reason)
    await expect(row).toContainText(movement.actor.subject)
    await expect(row.locator('time')).toHaveAttribute('datetime', new Date(movement.recorded_at_ms).toISOString())
  }
  await stock.getByText('Reconcile stock · 6 movements').click()
  const summary = stock.getByRole('table', { name: 'Stock reconciliation' })
  for (const [label, expected] of [['Opening stock', '100'], ['Receipts', '+ 5'], ['Issues', '− 15'],
    ['Corrections added', '+ 2'], ['Corrections removed', '− 1'], ['Reconciled balance', '91']]) {
    await expect(summary.getByRole('row').filter({ hasText: label }).getByRole('cell')).toHaveText(expected)
  }
  await expect(stock).toContainText('10 seed moved between vaults')
  await stock.locator('details').screenshot({ path: info.outputPath('extended-stock-reconciliation.png'), animations: 'disabled' })
  await expect(stock.locator('dl[aria-label="Vault balances"]')).toContainText('Linked store A · ' + site)
  const balances = stock.locator('dl[aria-label="Vault balances"]')
  await expect(balances.locator('dd')).toHaveText(['80 seed', '11 seed'])
  await balances.locator('..').screenshot({ path: info.outputPath('extended-stock-redacted.png'), animations: 'disabled' })
  await writeFile(info.outputPath('extended-receipts.json'), JSON.stringify({
    lot, accession: linked.accession, registration: state.registration.request_id,
    movements: receipts.map(movement => movement.id), zero: state.zero.receipt, read: readId,
  }))
  await page.goto('/seedlots/registry/' + lot + '#stock')
  await expect(page).toHaveURL(url => url.pathname + url.hash === '/seed-bank/lots/' + lot + '#stock')
  await expect(receiptPanel).toContainText(state.registration.request_id)
  await expect(stock.getByText('Total stock 91 seed', { exact: true })).toBeVisible()
  const vaultRequest = (url: URL) => url.pathname === vaultPath
  await page.route(vaultRequest, route => route.abort())
  await page.goto('/seed-bank/vault')
  await expect(page.getByText('Could not load vaults.', { exact: false })).toBeVisible()
  await expect(page.getByText('No vaults registered in this organization.')).toHaveCount(0)
  await expect(page.getByRole('article', { name: 'Linked store A' })).toHaveCount(0)
  await page.unroute(vaultRequest)
  const recovered = page.waitForResponse(r => vaultRequest(new URL(r.url())))
  await page.getByRole('button', { name: 'Retry vaults' }).click()
  expect(await (await recovered).json()).toEqual(vaults)
  for (const vault of vaults) {
    const panel = page.getByRole('article', { name: vault.name })
    await panel.getByText('Registration receipt').click()
    await expect(panel).toContainText(vault.registration.request_id)
    await expect(panel).toContainText(vault.registration.actor_subject)
    await expect(panel).toContainText(new Date(vault.registration.recorded_at_ms).toISOString())
    await expect(panel).toContainText(vault.registration.reason)
    await expect(panel).toContainText(site)
    if (vault.id === a) await panel.screenshot({ path: info.outputPath('extended-vault-registration.png'), animations: 'disabled' })
  }
  await expect(page.getByRole('button', { name: 'Add Vault' })).toHaveCount(0)
  await page.goto(`/studies/${study}?view=field&plot=${linked.wells[0].plot}`)
  const eventNote = page.getByRole('listitem').filter({ hasText: eventName })
  await expect(eventNote).toContainText('18.40 °C · soil_temperature')
}
