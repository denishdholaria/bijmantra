import { checkCommercialViews, checkLotBookmarks, guardLotReads, openResearchLots } from '../../helpers/seed-lot-navigation.mjs'
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { expect, test, type Locator, type Page, type TestInfo } from '@playwright/test'

interface Fixture {
  owner: string
  outsider: string
  password: string
  assemblies: [string, string, string, number][]
  maps: { physical: string; genetic: string; variant: string; otherVariant: string; recipient: string }
  exactMarkerReference: { map: string; variant: string; correct: string; wrong: string; sequence: string }
  dataset: {
    id: string; title: string; samples: string[]; oracle: string[][]; manifest: string; assembly: string
    columns: string[]; rows: string[]; sampleIds: string[]; referenceSet: string; sequence: string
  }
  vcfDataset: {
    id: string; name: string; sourceSha256: string; vcf: string; sample_ids: Record<string, string>
    oracle: string[][]
    sampleMapping: { label: string; sample_id: string; sample_name: string; accession_id: string | null }[]
  }
  seedLot: {
    id: string; name: string; reviewer: string; reviewerPassword: string
    accession: { id: string; number: string; name: string }
    movements: { total: string; massLot: string; readId: string; receipts: {
      id: string; stocktake_reference: string; stocktake_date: string; actor: { subject: string }; recorded_at_ms: number
    }[] }
  }
  publicReference: {
    name: string; build: string; map: string; assembly_pui: string; sequenceId: string; markerId: string
    source_uri: string; source_sha256: string; sequence: string; position: number; length: number
  }
  publicGeneticMap: {
    name: string; map: string; map_pui: string; source_uri: string; source_sha256: string
    linkage_group: string; limit: number; markers: { name: string; coordinate: number }[]
  }
}

async function signIn(page: Page, email: string, password: string) {
  await page.goto('/login')
  await page.locator('input[type=email]').fill(email)
  await page.locator('input[type=password]').fill(password)
  const login = page.waitForResponse(response => new URL(response.url()).pathname === '/api/auth/login')
  await page.locator('button[type=submit]').click()
  expect((await login).ok()).toBeTruthy()
  await page.waitForURL(/\/(gateway|dashboard)(?:[/?#]|$)/)
}

test('moves stock between two lots after PostgreSQL restore', async ({ page, baseURL }, info) => {
  test.setTimeout(300_000)
  const statePath = process.env.BRAPI_SEED_LOT_EXCHANGE_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI seed-lot-exchange harness')
  const fixture = JSON.parse(await readFile(statePath!, 'utf8')) as {
    owner: string; password: string; source: string; destination: string; vault: string; transfer: { id: string }
    batch: { source: string; destination: string; key: string }
    brapijs?: { key: string; payload: { units: string; toSeedLotDbId: string }[] }[]
  }
  await signIn(page, fixture.owner, fixture.password)
  await page.goto(`/seed-bank/lots/${fixture.destination}`)
  const ledger = page.getByRole('region', { name: 'Stock movements' })
  await expect(ledger.getByText('Total stock 7 seed', { exact: true })).toBeVisible()
  await expect(ledger.getByRole('link', { name: 'Source lot' })).toHaveAttribute('href', `/seed-bank/lots/${fixture.source}`)
  await expect(ledger.getByRole('row').filter({ hasText: fixture.transfer.id })).toHaveCount(1)
  await ledger.getByRole('link', { name: 'Source lot' }).click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + fixture.source)
  await expect(ledger.getByText('Total stock 80 seed', { exact: true })).toBeVisible()
  await ledger.getByRole('row').filter({ hasText: fixture.transfer.id }).getByRole('link', { name: 'Destination lot' }).click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + fixture.destination)
  await expect(ledger.getByText('Total stock 7 seed', { exact: true })).toBeVisible()
  await ledger.getByRole('combobox', { name: 'Movement', exact: true }).selectOption('lot_transfer')
  await ledger.getByRole('combobox', { name: 'Destination lot' }).selectOption(fixture.source)
  await ledger.getByRole('combobox', { name: 'Source vault' }).selectOption(fixture.vault)
  await ledger.getByRole('combobox', { name: 'Destination vault' }).selectOption(fixture.vault)
  await ledger.getByRole('textbox', { name: 'Quantity' }).fill('2')
  await ledger.getByRole('textbox', { name: 'Reason' }).fill('Return two seeds from the exchange lot')
  const path = `/api/v2/seed-bank/seed-lots/${fixture.destination}/movements`
  const committed: { id: string; recorded_at_ms: number }[] = []
  const attempts: unknown[] = []
  await page.route(url => url.pathname === path, async route => {
    if (route.request().method() !== 'POST' || attempts.length >= 2) return route.continue()
    attempts.push(route.request().postDataJSON())
    const original = await route.fetch()
    expect(original.status()).toBe(201)
    const receipt = await original.json()
    committed.push(receipt)
    if (attempts.length === 1) return route.abort('failed')
    // A successful HTTP status with a different movement ID cannot confirm this transfer.
    await route.fulfill({ response: original, json: { ...receipt, id: fixture.transfer.id } })
  })
  const retry = ledger.getByRole('button', { name: 'Retry same movement' })
  await ledger.getByRole('button', { name: 'Save movement' }).click()
  await expect(ledger.getByRole('alert')).toContainText('Movement could not be confirmed')
  await expect(ledger.getByRole('alert')).toContainText(committed[0].id)
  await expect(ledger.getByText(/Total stock/)).toHaveCount(0)
  await expect(ledger.getByRole('textbox', { name: 'Quantity' })).toBeDisabled()
  await expect(ledger.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  await ledger.screenshot({ path: info.outputPath('seed-lot-unconfirmed-transfer.png'), animations: 'disabled' })
  await retry.click()
  await expect(ledger.getByRole('alert')).toContainText('Receipt does not match')
  expect(committed[1]).toEqual(committed[0])
  await expect(ledger.getByText(/Total stock/)).toHaveCount(0)
  const saved = page.waitForResponse(response => response.request().method() === 'POST'
    && new URL(response.url()).pathname === path)
  await retry.click()
  const response = await saved
  expect(response.status()).toBe(201)
  const receipt = await response.json() as { id: string; actor: { subject: string } }
  expect(receipt.id).not.toBe(fixture.transfer.id)
  expect(receipt).toEqual(committed[0])
  expect(attempts[1]).toEqual(attempts[0])
  expect(response.request().postDataJSON()).toEqual(attempts[0])
  await expect(ledger.getByRole('status')).toContainText(receipt.id)
  await expect(ledger.getByText('Total stock 5 seed', { exact: true })).toBeVisible()
  await ledger.getByText('Reconcile stock · 3 movements').click()
  const summary = ledger.getByRole('table', { name: 'Stock reconciliation' })
  for (const [label, expected] of [['Opening stock', '0'], ['From other lots', '+ 7'], ['To other lots', '− 2'], ['Reconciled balance', '5']]) {
    await expect(summary.getByRole('row').filter({ hasText: label }).getByRole('cell')).toHaveText(expected)
  }
  const movement = ledger.getByRole('row').filter({ hasText: 'Return two seeds from the exchange lot' })
  await expect(movement).toContainText(receipt.actor.subject)
  await expect(movement).toContainText(receipt.id)
  await expect(movement.locator('time')).toHaveAttribute('datetime', new Date(committed[0].recorded_at_ms).toISOString())
  await page.screenshot({ path: info.outputPath('seed-lot-exchange-source.png'), fullPage: true, animations: 'disabled' })
  await ledger.locator('dl[aria-label="Vault balances"]').locator('..').screenshot({
    path: info.outputPath('exchange-five-redacted.png'), animations: 'disabled',
  })
  await movement.getByRole('link', { name: 'Destination lot' }).click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + fixture.source)
  await expect(ledger.getByText('Total stock 82 seed', { exact: true })).toBeVisible()
  await expect(ledger.getByRole('row').filter({ hasText: 'Return two seeds from the exchange lot' })).toHaveCount(1)
  await page.reload()
  await expect(ledger.getByText('Total stock 82 seed', { exact: true })).toBeVisible()
  const historyPath = `/api/v2/seed-bank/seed-lots/${fixture.source}/movements`
  const historyRequest = (url: URL) => url.pathname === historyPath
  await page.route(historyRequest, route => route.abort())
  await page.reload()
  await expect(ledger.getByRole('alert')).toContainText('Stock could not be verified')
  await expect(ledger.getByText(/Total stock/)).toHaveCount(0)
  await expect(ledger.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  await page.unroute(historyRequest)
  // The server read succeeds. A mismatched response must still withhold the balance and movement form.
  await page.route(historyRequest, async route => {
    const response = await route.fetch()
    await route.fulfill({ response, json: { ...await response.json(), total: '83' } })
  }, { times: 1 })
  await ledger.getByRole('button', { name: 'Retry stock history' }).click()
  await expect(ledger.getByRole('alert')).toContainText('Stock history does not match')
  await expect(ledger.getByText(/Total stock/)).toHaveCount(0)
  await expect(ledger.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  await expect(ledger.getByLabel('Stock history read receipt')).toHaveCount(0)
  await ledger.screenshot({ path: info.outputPath('stock-mismatch.png'), animations: 'disabled' })
  const recovered = page.waitForResponse(item => new URL(item.url()).pathname === historyPath)
  await ledger.getByRole('button', { name: 'Retry stock history' }).click()
  const readId = await (await recovered).headerValue('x-seed-lot-read-id')
  expect(readId).toMatch(/^[a-f0-9-]{36}$/)
  await expect(ledger.getByLabel('Stock history read receipt')).toHaveText(readId!)
  await expect(ledger.getByText('Total stock 82 seed', { exact: true })).toBeVisible()
  const authorization = await response.request().headerValue('authorization')
  expect(authorization !== null).toBeTruthy()
  const exchange = await page.request.get(`/brapi/v2/seedlots/transactions?transactionDbId=${receipt.id}`, {
    headers: { authorization: authorization! },
  })
  expect(exchange.ok()).toBeTruthy()
  expect(exchange.headers()['x-seed-lot-read-id']).toMatch(/^[a-f0-9-]{36}$/)
  expect((await exchange.json()).result.data).toEqual([expect.objectContaining({
    transactionDbId: receipt.id, fromSeedLotDbId: fixture.destination,
    toSeedLotDbId: fixture.source, amount: 2, units: 'seed',
  })])
  const [credited, debited] = await Promise.all([fixture.source, fixture.destination].map(id =>
    page.request.get(`/brapi/v2/seedlots/${id}`, { headers: { authorization: authorization! } }),
  ))
  expect(credited.ok() && debited.ok()).toBeTruthy()
  expect(credited.headers()['x-seed-lot-read-id']).toMatch(/^[a-f0-9-]{36}$/)
  expect((await credited.json()).result).toMatchObject({ amount: 82, units: 'seed' })
  expect((await debited.json()).result).toMatchObject({ amount: 5, units: 'seed' })
  await ledger.getByText('Reconcile stock · 3 movements').click()
  await ledger.locator('dl[aria-label="Vault balances"]').locator('..').screenshot({
    path: info.outputPath('exchange-eighty-two-redacted.png'), animations: 'disabled',
  })
  await writeFile(info.outputPath('exchange-receipts.json'), JSON.stringify({
    transfer: fixture.transfer.id, returned: receipt.id, recoveredRead: readId,
    stockRead: credited.headers()['x-seed-lot-read-id'], batch: fixture.batch.key,
  }))
  await page.screenshot({ path: info.outputPath('seed-lot-exchange-destination.png'), fullPage: true, animations: 'disabled' })
  const openedBatch = page.waitForResponse(response => response.request().method() === 'GET'
    && new URL(response.url()).pathname === `/api/v2/seed-bank/seed-lots/${fixture.batch.destination}/movements`)
  await page.goto(`/seed-bank/lots/${fixture.batch.destination}`)
  await expect(ledger.getByText('Total stock 7 seed', { exact: true })).toBeVisible()
  expect(await (await openedBatch).headerValue('x-seed-lot-read-id')).toMatch(/^[a-f0-9-]{36}$/)
  for (const index of [1, 2]) {
    const row = ledger.getByRole('row').filter({ hasText: `Synthetic batch transfer ${index}` })
    await expect(row).toContainText(receipt.actor.subject)
    await expect(row).toContainText(fixture.batch.key)
  }
  await page.screenshot({ path: info.outputPath('brapi-seed-lot-batch-after-restore.png'), fullPage: true, animations: 'disabled' })
  await ledger.getByRole('link', { name: 'Source lot' }).first().click()
  await expect(ledger.getByText('Total stock 3 seed', { exact: true })).toBeVisible()
  if (fixture.brapijs) {
    const mass = fixture.brapijs.find(batch => batch.payload[0].units === 'g')
    if (!mass) throw new Error('Missing BrAPI.js gram batch')
    await page.goto(`/seed-bank/lots/${mass.payload[0].toSeedLotDbId}`)
    await expect(ledger.getByText('Total stock 9223372036854.775806 g', { exact: true })).toBeVisible()
    for (const [index, quantity] of ['9223372036854.775805', '0.000001'].entries()) {
      const row = ledger.getByRole('row').filter({ hasText: `Synthetic batch transfer ${index + 1}` })
      await expect(row.getByRole('cell', { name: quantity + ' g', exact: true })).toBeVisible()
      await expect(row).toContainText(mass.key)
    }
    await ledger.screenshot({ path: info.outputPath('brapijs-grams-restored.png'), animations: 'disabled' })
    await ledger.getByRole('link', { name: 'Source lot' }).first().click()
    await expect(ledger.getByText('Total stock 0.000001 g', { exact: true })).toBeVisible()
  }
  await page.goto('/seed-operations/lots')
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots')
  await expect(page.getByRole('heading', { name: 'Research Seed Lots', exact: true })).toBeVisible()
  await page.getByRole('link', { name: 'Register seed lot', exact: true }).click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/new')
  await page.getByLabel('Find an accession by number or name').fill('Lot pilot accession')
  await page.getByRole('link', { name: /Lot pilot accession/ }).click()
  await page.getByLabel('Lot number', { exact: true }).fill('LOT-0007')
  await page.getByLabel('Registration reason').fill('Reject a duplicated physical label')
  const attempted = page.waitForResponse(item => item.url().endsWith('/germplasm/seed-lots/registrations'))
  await page.getByRole('button', { name: 'Register seed lot' }).click()
  expect((await attempted).status()).toBe(409)
  await expect(page.getByRole('alert').filter({ hasText: 'Registration could not be confirmed' })).toBeVisible()
  await page.getByLabel('Lot number', { exact: true }).fill('LABEL-0008')
  await page.getByLabel('Registration reason').fill('Separate physical label')
  await page.getByRole('button', { name: 'Register seed lot' }).click()
  await expect(page.getByRole('heading', { name: 'LABEL-0008' })).toBeVisible()
  await expect(page.getByRole('region', { name: 'Registration receipt' })).toContainText('Separate physical label')
  await expect(ledger.getByText('Opening stocktake required to establish a balance.')).toBeVisible()

})

test('reviews reference and map coordinates after restart and records a marker', async ({ page, browser, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  await signIn(page, state.owner, state.password)
  await page.goto('/references')
  await expect(page.getByRole('heading', { name: 'Genome References' })).toBeVisible()
  for (const [index, [setId, referenceId, pui, length]] of state.assemblies.entries()) {
    const name = `Synthetic crop assembly ${index + 1}`
    const filtered = page.waitForResponse(response => {
      const url = new URL(response.url())
      return url.pathname === '/brapi/v2/references' && url.searchParams.get('referenceSetDbId') === setId
    })
    await page.getByRole('combobox', { name: 'Reference set' }).click()
    await page.getByRole('option', { name, exact: true }).click()
    await expect(page.getByText(pui, { exact: true })).toBeVisible()
    const response = await filtered
    expect(response.ok()).toBeTruthy()
    const sequences = (await response.json()).result.data as { referenceSetDbId: string }[]
    expect(sequences).toEqual(expect.arrayContaining([expect.objectContaining({
      referenceDbId: referenceId, referenceSetDbId: setId, referenceName: 'chr01', length,
    })]))
    expect(sequences.every(sequence => sequence.referenceSetDbId === setId)).toBeTruthy()
    const row = page.getByRole('row').filter({ has: page.getByRole('cell', { name: 'chr01', exact: true }) })
    await expect(row).toHaveCount(1)
    await expect(row).toContainText(name)
    await expect(row).toContainText(`${(length / 1000).toFixed(2)} Kb`)
  }
  await page.screenshot({ path: info.outputPath('reference-versions-after-restart.png'), fullPage: true, animations: 'disabled' })

  const context = await browser.newContext({ baseURL })
  try {
    const outsider = await context.newPage()
    await signIn(outsider, state.outsider, state.password)
    const listed = outsider.waitForResponse(response => new URL(response.url()).pathname === '/brapi/v2/references')
    await outsider.goto('/references')
    expect((await (await listed).json()).result.data).toEqual([])
    await expect(outsider.getByRole('heading', { name: 'All References' })).toBeVisible()
    await expect(outsider.getByText('No reference sequences available.', { exact: true })).toBeVisible()
    await expect(outsider.getByText(state.assemblies[0][2], { exact: true })).toHaveCount(0)
    await outsider.goto('/variantsets')
    await expect(outsider.getByText('No committed genotype datasets found.')).toBeVisible()
  } finally {
    await context.close()
  }
  await verifyMappedCoordinates(page, state, info)

})

test('limits restored reference sharing to map metadata and honours revocation', async ({ page, browser, baseURL }, info) => {
  test.setTimeout(300_000)
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const [build, sequence, assembly, length] = state.assemblies[0]
  const { physical, variant, otherVariant, recipient } = state.maps
  await signIn(page, state.owner, state.password)
  const positions = page.waitForResponse(item => {
    const url = new URL(item.url())
    return url.pathname === '/brapi/v2/markerpositions' && url.searchParams.get('mapDbId') === physical
  })
  await page.goto(`/markerpositions?map=${physical}`)
  const response = await positions
  const authorization = await response.request().headerValue('authorization')
  expect(authorization).toBeTruthy()
  const headers = { authorization: authorization! }
  const original = (await response.json()).result.data
  expect(original).toHaveLength(1)
  expect(original[0].additionalInfo).toMatchObject({ referenceDbId: sequence, coordinate: length, unit: 'bp' })
  await expect(page.getByRole('cell', { name: `${length} bp`, exact: true })).toBeVisible()
  const details = await downloadMarkerDetails(page)
  expect(details[0][7]).toBe(original[0].additionalInfo.markerPositionDbId)
  expect(details[0][11]).toBe(build)
  expect(details[0].slice(13, 15)).toEqual([assembly, sequence])
  const command = `/api/v2/genotyping/genome-maps/${physical}/marker-positions`
  const data = { linkage_group: 'chr01', position: length, unit: 'bp' }
  expect((await page.request.post(command, { headers, data: { ...data, variant_id: otherVariant } })).status()).toBe(400)

  const grants = `/api/v2/genotyping/reference-sets/${build}/shares`
  const grant = await page.request.post(grants, { headers, data: { reference_set_id: build, recipient_tenant_id: recipient } })
  expect(grant.ok()).toBeTruthy()
  const context = await browser.newContext({ baseURL })
  try {
    const outsider = await context.newPage()
    await signIn(outsider, state.outsider, state.password)
    const path = `/brapi/v2/maps/${physical}/linkagegroups`
    await outsider.goto('/genomemaps')
    const card = outsider.getByRole('region', { name: 'Synthetic physical map', exact: true })
    await expect(card).toContainText('Shared with your organization')
    const listed = outsider.waitForResponse(item => new URL(item.url()).pathname === path)
    await card.getByRole('button', { name: 'View linkage groups' }).click()
    const groups = await listed
    const [group] = (await groups.json()).result.data
    expect(group.additionalInfo).toMatchObject({ referenceDbId: sequence, coordinateLimit: length })
    expect(group).not.toHaveProperty('markerCount')
    const token = await groups.request().headerValue('authorization')
    expect(token).toBeTruthy()
    const recipientHeaders = { authorization: token! }
    await card.screenshot({ path: info.outputPath('shared-map.png'), animations: 'disabled' })
    await card.getByRole('link', { name: 'View Markers' }).click()
    await expect(outsider.getByText('No validated marker positions found.')).toBeVisible()
    await expect(outsider.getByRole('button', { name: 'Record marker position' })).toHaveCount(0)
    await expect(outsider.getByRole('button', { name: 'Export TSV with map details' })).toBeDisabled()
    expect((await outsider.request.post(command, {
      headers: recipientHeaders, data: { ...data, variant_id: variant },
    })).status()).toBe(404)
    expect((await page.request.delete(`${grants}/${recipient}`, { headers })).status()).toBe(204)
    await outsider.reload()
    await expect(outsider.getByText('The selected map is unavailable.')).toBeVisible()
    expect((await outsider.request.get(path, { headers: recipientHeaders })).status()).toBe(404)
    expect((await (await page.request.get(response.url(), { headers })).json()).result.data).toEqual(original)
  } finally {
    await context.close()
  }
})

async function downloadMarkerDetails(page: Page) {
  const saved = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export TSV with map details', exact: true }).click()
  const file = await saved
  expect(file.suggestedFilename()).toBe('marker_positions_with_map.tsv')
  const [header, ...lines] = (await readFile(await file.path(), 'utf8')).split('\n')
  expect(header.split('\t').slice(7)).toEqual([
    'Marker position ID', 'Map PUI', 'Map type', 'Coordinate origin', 'Reference set ID',
    'Reference set name', 'Assembly PUI', 'Reference sequence ID', 'Map report URI', 'Map report SHA-256',
  ])
  return lines.filter(Boolean).map(line => line.split('\t'))
}

test('reopens a published assembly report and its coordinate fixture after restart', async ({ page, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const fixture = state.publicReference
  await signIn(page, state.owner, state.password)
  await page.goto('/references')
  await page.getByRole('combobox', { name: 'Reference set' }).click()
  await page.getByRole('option', { name: fixture.name, exact: true }).click()
  const assembly = page.getByRole('region', { name: fixture.name, exact: true })
  await expect(assembly.getByRole('link', { name: 'Assembly report', exact: true })).toHaveAttribute('href', fixture.source_uri)
  await expect(assembly.getByText(fixture.source_sha256, { exact: true })).toBeVisible()
  const row = page.getByRole('row').filter({ has: page.getByRole('cell', { name: fixture.sequence, exact: true }) })
  await expect(row).toContainText(`${(fixture.length / 1_000_000).toFixed(2)} Mb`)
  await page.screenshot({ path: info.outputPath('published-reference-provenance.png'), animations: 'disabled' })
  await page.route(url => url.pathname === '/brapi/v2/markerpositions' && url.searchParams.get('mapDbId') === fixture.map,
    async route => {
      const response = await route.fetch()
      const body = await response.json()
      body.result.data[0].additionalInfo.referenceDbId = state.assemblies[0][1]
      await route.fulfill({ response, json: body })
    }, { times: 1 })
  await page.goto(`/markerpositions?map=${fixture.map}`)
  await expect(page.getByRole('alert').filter({ hasText: 'Cannot verify marker positions' })).toBeVisible()
  await expect(page.getByRole('cell', { name: `${fixture.position} bp`, exact: true })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Export TSV', exact: true })).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Export TSV with map details' })).toBeDisabled()
  await page.screenshot({ path: info.outputPath('marker-sequence-refused.png'), animations: 'disabled' })
  await page.getByRole('button', { name: 'Retry coordinate check' }).click()
  await expect(page.getByRole('cell', { name: `${fixture.position} bp`, exact: true })).toBeVisible()
  await expect(page.getByText(fixture.assembly_pui, { exact: false }).first()).toBeVisible()
  await expect(page.getByRole('cell', { name: fixture.sequenceId, exact: true })).toBeVisible()
  const detailed = await downloadMarkerDetails(page)
  expect(detailed).toHaveLength(1)
  expect(detailed[0].slice(3)).toEqual([
    fixture.map, fixture.sequence, String(fixture.position), 'bp', fixture.markerId, 'urn:fixture:rice:asm3414082v1',
    'Physical', '1', fixture.build, fixture.name, fixture.assembly_pui, fixture.sequenceId, '', '',
  ])
  await page.screenshot({ path: info.outputPath('published-reference-coordinate.png'), animations: 'disabled' })
})

test('isolates commercial views before and after viewing a restored research lot', async ({ page, baseURL }, info) => {
  test.setTimeout(240_000)
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  await signIn(page, state.owner, state.password)
  const assertReadOnly = await guardLotReads(page)
  for (const width of [1366, 390]) {
    await page.setViewportSize({ width, height: 900 })
    await checkCommercialViews(page)
    await openResearchLots(page)
    await checkLotBookmarks(page, state.seedLot.accession.id)
    await expect(page.getByRole('heading', { name: state.seedLot.name, exact: true })).toBeVisible()
    await expect(page.getByText('Total stock 87 seed', { exact: true })).toBeVisible()
    await checkCommercialViews(page, {
      warm: true,
      onScreen: async (main: Locator, route: string) => {
        await expect(main).not.toContainText(state.seedLot.name)
        await expect(main).not.toContainText(state.seedLot.id)
        await main.screenshot({ path: info.outputPath('commercial-' + route + '-' + width + '.png'), animations: 'disabled' })
      },
    })
    assertReadOnly()
  }
})

test('navigates between a persisted accession and its linked seed lots after restore', async ({ page, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const { id, name, reviewer, reviewerPassword, accession, movements } = state.seedLot
  await signIn(page, reviewer, reviewerPassword)
  const assertReadOnly = await guardLotReads(page)
  const records = await openResearchLots(page)
  const identity = records.find(row => row.seedLotDbId === id)
  expect(identity).toMatchObject({ seedLotName: name, contentMixture: [{ germplasmDbId: accession.id }] })
  expect(identity).not.toHaveProperty('amount')
  expect(identity).not.toHaveProperty('units')
  await expect(page.getByRole('row').filter({ hasText: name })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Register seed lot' })).toHaveCount(0)
  const linkedLot = page.getByRole('link', { name, exact: true })
  await expect(linkedLot).toHaveAttribute('href', `/seed-bank/lots/${id}`)
  await expect(page.getByRole('row').filter({ hasText: 'Pilot lot without accession' }))
    .toContainText('No accession linked')
  const readHistory = () => page.waitForResponse(item => item.request().method() === 'GET'
    && new URL(item.url()).pathname === '/api/v2/seed-bank/seed-lots/' + id + '/movements')
  const history = readHistory()
  await linkedLot.click()
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + id)
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Back to Research Seed Lots', exact: true })).toBeVisible()
  await expect(page.getByText(id, { exact: true })).toBeVisible()
  const accessionLink = page.getByRole('link', { name: accession.name, exact: true })
  await expect(accessionLink).toHaveAttribute('href', `/seed-bank/accessions/${accession.id}`)
  const ledger = page.getByRole('region', { name: 'Stock movements' })
  await expect(ledger.getByText('Total stock 87 seed', { exact: true })).toBeVisible()
  await expect(ledger.getByRole('table', { name: 'Movement history' }).getByRole('row')).toHaveCount(5)
  await expect(ledger.getByRole('row').filter({ hasText: 'Opening stocktake' })).toContainText(movements.receipts[0].actor.subject)
  await expect(ledger).toContainText(movements.receipts[0].stocktake_reference)
  await expect(ledger).toContainText(movements.receipts[0].stocktake_date)
  await expect(ledger.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  const firstRead = await (await history).headerValue('x-seed-lot-read-id')
  expect(firstRead).toMatch(/^[a-f0-9-]{36}$/)
  expect(firstRead).not.toBe(movements.readId)
  await expect(ledger.getByLabel('Stock history read receipt')).toHaveText(firstRead!)
  expect(movements.receipts).toHaveLength(4)
  for (const receipt of movements.receipts) {
    const row = ledger.getByRole('row').filter({ hasText: receipt.id })
    await expect(row).toContainText(receipt.actor.subject)
    await expect(row.locator('time')).toHaveAttribute('datetime', new Date(receipt.recorded_at_ms).toISOString())
  }
  const balances = ledger.locator('dl[aria-label="Vault balances"]')
  await expect(balances.locator('dd')).toHaveText(['75 seed', '12 seed'])
  await ledger.getByText('Reconcile stock · 4 movements').click()
  await balances.locator('..').screenshot({ path: info.outputPath('reference-stock-redacted.png'), animations: 'disabled' })
  await ledger.screenshot({ path: info.outputPath('seed-lot-movements-after-restore.png'), animations: 'disabled' })
  await page.screenshot({ path: info.outputPath('seed-lot-after-restart.png'), animations: 'disabled' })
  await accessionLink.click()
  await expect(page.getByRole('heading', { name: accession.number, exact: true })).toBeVisible()
  const filteredRegistry = `/seed-bank/lots?germplasmDbId=${accession.id}`
  const viewLinkedLots = page.getByRole('link', { name: 'View linked seed lots', exact: true })
  await expect(viewLinkedLots).toHaveAttribute('href', filteredRegistry)
  const filtered = page.waitForResponse(item => {
    const url = new URL(item.url())
    return url.pathname === '/brapi/v2/seedlots' && url.searchParams.get('germplasmDbId') === accession.id
  })
  await viewLinkedLots.click()
  expect((await filtered).status()).toBe(200)
  await expect(page.getByRole('table').getByRole('link')).toHaveText([name, 'Second lot with accession'])
  await page.reload()
  await expect(page.getByRole('table').getByRole('link')).toHaveText([name, 'Second lot with accession'])
  await page.screenshot({ path: info.outputPath('seed-lots-for-accession.png'), animations: 'disabled' })
  const suffix = '?germplasmDbId=' + accession.id + '#stock'
  await page.goto('/seedlots/registry' + suffix)
  const filteredList = (url: URL) => url.pathname + url.search + url.hash === filteredRegistry + '#stock'
  await expect(page).toHaveURL(filteredList)
  await expect(linkedLot).toHaveAttribute('href', '/seed-bank/lots/' + id + suffix)
  await linkedLot.click()
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  const fresh = readHistory()
  await page.reload()
  const freshId = await (await fresh).headerValue('x-seed-lot-read-id')
  expect(freshId).toMatch(/^[a-f0-9-]{36}$/)
  expect(new Set([movements.readId, firstRead, freshId]).size).toBe(3)
  await expect(ledger.getByLabel('Stock history read receipt')).toHaveText(freshId!)
  await expect(ledger.getByText('Total stock 87 seed', { exact: true })).toBeVisible()
  await writeFile(info.outputPath('reference-receipts.json'), JSON.stringify({
    accession: accession.id, lot: id, movements: movements.receipts.map(item => item.id),
    originalRead: movements.readId, firstRead, freshRead: freshId,
  }))
  await page.goBack()
  await expect(page).toHaveURL(filteredList)
  await linkedLot.click()
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  await page.getByRole('link', { name: 'Back to Research Seed Lots', exact: true }).click()
  await expect(page).toHaveURL(filteredList)
  await expect(page.getByRole('table').getByRole('link')).toHaveText([name, 'Second lot with accession'])
  await page.getByRole('link', { name: 'Show all seed lots', exact: true }).click()
  await expect(page.getByRole('row').filter({ hasText: 'Pilot lot without accession' })).toBeVisible()
  assertReadOnly()
})

test('keeps restored lot bookmarks read-only for a reviewer', async ({ page, baseURL }) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const { seedLot } = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const { id, name, reviewer, reviewerPassword } = seedLot
  await signIn(page, reviewer, reviewerPassword)
  const assertReadOnly = await guardLotReads(page)
  const ledger = page.getByRole('region', { name: 'Stock movements' })
  for (const oldDetail of ['/seedlots/' + id, '/seedlots/registry/' + id, '/seedlots/' + id + '/edit']) {
    await page.goto(oldDetail)
    await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + id)
    await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
    await expect(page.getByText('Current Stock', { exact: true })).toHaveCount(0)
    await expect(ledger.getByText('Total stock 87 seed', { exact: true })).toBeVisible()
    await expect(ledger.getByRole('button', { name: 'Save movement' })).toHaveCount(0)
  }
  await expect(page.getByRole('note').filter({ hasText: 'stock correction' })).toBeVisible()
  await page.goto('/seedlots/new')
  await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/new')
  await expect(page.getByText('Registration requires accession read and write permissions.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Register seed lot' })).toHaveCount(0)
  assertReadOnly()
})

test('withholds restored foreign lots from filtered lists, canonical details and old bookmarks', async ({ page, baseURL }) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const { id, name, accession } = state.seedLot
  await signIn(page, state.outsider, state.password)
  const assertReadOnly = await guardLotReads(page)
  await page.goto('/seed-bank/lots?germplasmDbId=' + accession.id)
  await expect(page.getByText('No registered seed lots linked to this accession.', { exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name, exact: true })).toHaveCount(0)
  for (const path of ['/seed-bank/lots/', '/seedlots/registry/']) {
    const response = page.waitForResponse(item => new URL(item.url()).pathname === '/brapi/v2/seedlots/' + id)
    await page.goto(path + id)
    await expect(page).toHaveURL(url => url.pathname === '/seed-bank/lots/' + id)
    expect((await response).status()).toBe(404)
    await expect(page.getByRole('alert')).toContainText('Could not load this registered seed lot')
    await expect(page.getByText(accession.id, { exact: true })).toHaveCount(0)
    await expect(page.getByRole('region', { name: 'Stock movements' })).toHaveCount(0)
  }
  assertReadOnly()
})

test('records an exact opening mass from the lot registry', async ({ page }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  await signIn(page, state.owner, state.password)
  await page.goto(`/seed-bank/lots/${state.seedLot.movements.massLot}`)
  const ledger = page.getByRole('region', { name: 'Stock movements' })
  await expect(ledger.getByText('Opening stocktake required to establish a balance.', { exact: true })).toBeVisible()
  await ledger.getByLabel('Destination vault').selectOption({ label: 'Movement test vault A' })
  await ledger.getByLabel('Quantity').fill('0.001234567')
  await ledger.getByLabel('Unit', { exact: true }).selectOption('kg')
  await ledger.getByLabel('Stocktake reference').fill('Synthetic precision stocktake')
  await ledger.getByLabel('Stocktake date').fill('2026-12-01')
  await ledger.getByLabel('Reason').fill('Verified the measured mass in the fixture vault')
  const saved = page.waitForResponse(response => response.request().method() === 'POST'
    && new URL(response.url()).pathname.endsWith('/movements'))
  await ledger.getByRole('button', { name: 'Save movement' }).click()
  expect((await saved).status()).toBe(201)
  await expect(ledger.getByText('Total stock 1.234567 g', { exact: true })).toBeVisible()
  await page.reload()
  await expect(ledger.getByText('Total stock 1.234567 g', { exact: true })).toBeVisible()
  await expect(ledger.getByRole('row').filter({ hasText: 'Opening stocktake' })).toContainText('Synthetic precision stocktake')
  await ledger.screenshot({ path: info.outputPath('seed-lot-opening-mass.png'), animations: 'disabled' })
})

test('reviews published linkage evidence and exports decimal cM after restart', async ({ page, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const fixture = state.publicGeneticMap
  await signIn(page, state.owner, state.password)
  await page.goto('/genomemaps')
  const card = page.getByRole('region', { name: fixture.name, exact: true })
  await expect(card.getByRole('link', { name: 'Open map report', exact: true })).toHaveAttribute('href', fixture.source_uri)
  await expect(card.getByText(fixture.source_sha256, { exact: true })).toBeVisible()
  await expect(card.getByText(fixture.map_pui, { exact: true })).toBeVisible()
  await card.getByRole('button', { name: 'View linkage groups' }).click()
  await expect(card.getByText(`${fixture.linkage_group} · limit ${fixture.limit} cM`, { exact: true })).toBeVisible()
  await card.screenshot({ path: info.outputPath('published-linkage-map.png'), animations: 'disabled' })
  await card.getByRole('link', { name: 'View Markers' }).click()
  await expect(page.getByLabel('Genome map')).toHaveValue(fixture.map)
  for (const marker of fixture.markers) {
    const row = page.getByRole('row').filter({ has: page.getByRole('cell', { name: marker.name, exact: true }) })
    await expect(row.getByRole('cell', { name: `${marker.coordinate} cM`, exact: true })).toBeVisible()
  }
  const exporting = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export TSV', exact: true }).click()
  const exported = await exporting
  const tsv = await readFile(await exported.path(), 'utf8')
  for (const marker of fixture.markers) {
    expect(tsv).toContain(`${fixture.linkage_group}\t${marker.coordinate}\tcM\n`)
  }
  const detailed = await downloadMarkerDetails(page)
  expect(detailed).toHaveLength(fixture.markers.length)
  for (const marker of fixture.markers) {
    const fields = detailed.find(row => row[0] === marker.name)!
    expect(fields.slice(3, 7)).toEqual([fixture.map, fixture.linkage_group, String(marker.coordinate), 'cM'])
    expect(fields.slice(8)).toEqual([fixture.map_pui, 'Genetic', '0', '', '', '', '', fixture.source_uri, fixture.source_sha256])
  }
  await page.screenshot({ path: info.outputPath('published-linkage-markers.png'), animations: 'disabled' })
  // Exercise native pagination with a single real marker per server page.
  await page.route(url => url.pathname === '/brapi/v2/markerpositions', route => {
    const url = new URL(route.request().url())
    url.searchParams.set('pageSize', '1')
    return route.continue({ url: url.toString() })
  })
  await page.reload()
  await expect(page.getByText(/Page 1 of 2/)).toBeVisible()
  const first = await downloadMarkerDetails(page)
  expect(first).toHaveLength(1)
  await page.getByRole('button', { name: 'Next page', exact: true }).click()
  await expect(page.getByText(/Page 2 of 2/)).toBeVisible()
  const second = await downloadMarkerDetails(page)
  expect(second).toHaveLength(1)
  expect([...first, ...second]).toEqual(detailed)
})

test('reviews a persisted VCF receipt and imports a checked VCF from the browser', async ({ page, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const fixture = state.vcfDataset
  async function verifyMapping(card: Locator) {
    const mapping = card.getByRole('table', { name: 'Committed sample mapping' })
    await expect(mapping.getByRole('rowheader')).toHaveText(Object.keys(fixture.sample_ids))
    for (const [label, id] of Object.entries(fixture.sample_ids)) {
      const row = mapping.getByRole('row').filter({ has: page.getByRole('rowheader', { name: label, exact: true }) })
      await expect(row.getByRole('link', { name: id, exact: true })).toHaveAttribute('href', `/samples/${id}`)
    }
    return mapping
  }
  await signIn(page, state.owner, state.password)
  await page.goto('/variantsets')
  const prior = page.getByRole('region', { name: fixture.name, exact: true })
  const mappingRequest = (url: URL) => url.pathname === '/brapi/v2/callsets' && url.searchParams.get('variantSetDbId') === fixture.id
  await page.route(mappingRequest, route => route.fulfill({ json: { result: { data: [] } } }))
  await prior.getByRole('button', { name: 'Review import receipt' }).click()
  await expect(prior.getByText(fixture.sourceSha256, { exact: true })).toBeVisible()
  await expect(prior.getByText(state.owner, { exact: true })).toBeVisible()
  await expect(prior.getByRole('alert')).toContainText('Unable to load all 3 committed sample mappings.')
  await expect(prior.getByRole('table', { name: 'Committed sample mapping' })).toHaveCount(0)
  await page.unroute(mappingRequest)
  await prior.getByRole('button', { name: 'Retry sample mappings' }).click()
  const mapping = await verifyMapping(prior)
  await prior.screenshot({ path: info.outputPath('vcf-receipt-after-restart.png'), animations: 'disabled' })
  const firstSample = fixture.sampleMapping[0]
  const firstId = firstSample.sample_id
  await mapping.getByRole('link', { name: firstId, exact: true }).click()
  await expect(page).toHaveURL(new RegExp(`/samples/${firstId}$`))
  await expect(page.getByRole('heading', { name: firstSample.sample_name, exact: true })).toBeVisible()
  await page.goto('/variantsets')
  await prior.getByRole('link', { name: 'Open allele matrix' }).click()
  await expect(page).toHaveURL(new RegExp(fixture.id))
  const table = page.getByRole('table', { name: 'Genotype calls by variant and sample' })
  await expect(table.getByRole('columnheader')).toHaveText(['Variant', ...Object.keys(fixture.sample_ids)])
  for (const [index, calls] of fixture.oracle.entries()) {
    const row = table.getByRole('row').filter({ has: page.getByRole('rowheader', { name: `vcf-marker-${index + 1}`, exact: true }) })
    await expect(row.getByRole('cell')).toHaveText(calls)
  }

  await page.goto('/variantsets')
  await page.getByRole('button', { name: 'New VCF import', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Import a VCF dataset' })
  await dialog.getByLabel('Dataset name').fill('Browser VCF import')
  await dialog.getByLabel('Reference assembly').selectOption(state.assemblies[0][0])
  async function previewFile(name: string, content: string) {
    await dialog.getByLabel('VCF file').setInputFiles({
      name, mimeType: 'text/plain', buffer: Buffer.from(content),
    })
    for (const [label, id] of Object.entries(fixture.sample_ids)) {
      await dialog.getByLabel(`Sample ID for ${label}`, { exact: true }).fill(id)
    }
    await dialog.getByRole('button', { name: 'Preview VCF', exact: true }).click()
  }
  const wrongLength = fixture.vcf.replace('length=1000>', 'length=1001>')
  expect(wrongLength).not.toBe(fixture.vcf)
  await previewFile('wrong-contig-length.vcf', wrongLength)
  await expect(dialog.getByRole('alert')).toContainText('VCF line 3: declared contig length does not match the selected assembly')
  await expect(dialog.getByRole('button', { name: 'Import VCF', exact: true })).toHaveCount(0)
  await dialog.screenshot({ path: info.outputPath('vcf-contig-length-rejected.png'), animations: 'disabled' })
  const fileLimit = 1024 * 1024
  const sourceHeader = '##source="'
  const sourceEnd = '"\n'
  const padding = fileLimit - Buffer.byteLength(fixture.vcf + sourceHeader + sourceEnd)
  const annotation = sourceHeader + '\\\\'.repeat(Math.floor(padding / 2)) + 'a'.repeat(padding % 2) + sourceEnd
  const escapedVcf = fixture.vcf.replace('#CHROM\t', annotation + '#CHROM\t')
  expect(Buffer.byteLength(escapedVcf)).toBe(fileLimit)
  const browserName = 'Browser VCF import with escaped metadata '.padEnd(160, 'x')
  await dialog.getByLabel('Dataset name').fill(browserName)
  const previewResponse = page.waitForResponse(response =>
    new URL(response.url()).pathname === '/api/v2/genotyping/genotype-datasets/vcf/preview')
  await previewFile('plant-genotypes-with-source.vcf', escapedVcf)
  const preview = await previewResponse
  expect(preview.request().postDataBuffer()?.length).toBeGreaterThan(2 * fileLimit)
  expect(preview.status()).toBe(200)
  expect(preview.headers()['cache-control']).toBe('no-store')
  const sourceSha256 = createHash('sha256').update(escapedVcf).digest('hex')
  expect(await preview.json()).toMatchObject({
    source: { sha256: sourceSha256 }, sample_mapping: fixture.sampleMapping,
  })
  await expect(dialog.getByRole('status')).toHaveText('4 variants · 3 samples · 11 calls · 1 missing')
  await expect(dialog.getByRole('definition').filter({ hasText: sourceSha256 })).toBeVisible()
  await expect(dialog.getByRole('definition').filter({ hasText: state.assemblies[0][2] })).toBeVisible()
  const reviewedSamples = dialog.getByRole('table', { name: 'Resolved sample mapping' })
  await expect(reviewedSamples.getByRole('rowheader')).toHaveText(fixture.sampleMapping.map(sample => sample.label))
  for (const sample of fixture.sampleMapping) {
    const row = reviewedSamples.getByRole('row').filter({ has: page.getByRole('rowheader', { name: sample.label, exact: true }) })
    await expect(row.getByText(sample.sample_name, { exact: true })).toBeVisible()
    await expect(row.getByText(sample.sample_id, { exact: true })).toBeVisible()
    await expect(row.getByText(sample.accession_id ?? 'No accession linked', { exact: true })).toBeVisible()
  }
  await reviewedSamples.screenshot({ path: info.outputPath('vcf-resolved-sample-mapping.png'), animations: 'disabled' })
  await page.screenshot({ path: info.outputPath('vcf-browser-preview.png'), animations: 'disabled' })
  await dialog.getByRole('button', { name: 'Import VCF', exact: true }).click()
  await expect(page.getByRole('status').filter({ hasText: 'VCF imported.' })).toBeVisible()
  await expect(page.getByRole('region', { name: browserName, exact: true })).toBeVisible()
  await page.reload()
  const browserDataset = page.getByRole('region', { name: browserName, exact: true })
  await browserDataset.getByRole('button', { name: 'Review import receipt' }).click()
  await expect(browserDataset.getByText(sourceSha256, { exact: true })).toBeVisible()
  await verifyMapping(browserDataset)
})

async function verifyMappedCoordinates(page: Page, state: Fixture, info: TestInfo) {
  const [build, sequence, assembly, sequenceLength] = state.assemblies[0]
  await page.goto('/genomemaps')
  const physical = page.getByRole('region', { name: 'Synthetic physical map', exact: true })
  await expect(physical).toContainText(assembly)
  await expect(physical).toContainText('1 bp')
  await physical.getByRole('button', { name: 'View linkage groups' }).click()
  await expect(physical).toContainText(`chr01 · limit ${sequenceLength} bp`)
  await expect(page.getByText('Legacy map without declared units', { exact: false })).toContainText('Coordinate units unavailable')
  await physical.screenshot({ path: info.outputPath('physical-map-after-restart.png'), animations: 'disabled' })
  await physical.getByRole('link', { name: 'View Markers' }).click()
  await expect(page).toHaveURL(new RegExp(state.maps.physical))
  await expect(page.getByRole('cell', { name: `${sequenceLength} bp`, exact: true })).toBeVisible()
  await page.getByLabel('Genome map').selectOption(state.maps.genetic)
  await expect(page.getByRole('cell', { name: '3.125 cM', exact: true })).toBeVisible()
  const exportRequested = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export TSV', exact: true }).click()
  const exported = await exportRequested
  expect(await readFile(await exported.path(), 'utf8')).toContain('LG1\t3.125\tcM\n')
  await page.screenshot({ path: info.outputPath('genetic-marker-after-restart.png'), animations: 'disabled' })

  await page.goto('/genomemaps')
  await page.getByRole('button', { name: 'New Map', exact: true }).click()
  await page.getByLabel('Map name', { exact: true }).fill('Browser physical map')
  await page.getByLabel('Permanent map identifier').fill('urn:fixture:browser-map:v1')
  const report = 'https://example.test/maps/browser-physical'
  const digest = 'a'.repeat(64)
  await page.getByLabel('Source report URL', { exact: true }).fill(report)
  await page.getByLabel('Source report SHA-256', { exact: true }).fill(digest)
  await page.getByLabel('Crop', { exact: true }).fill('Rice')
  await page.getByLabel('Reference assembly').selectOption(build)
  await page.getByLabel('Linkage group name').fill('chr01')
  await page.getByLabel('Reference sequence').selectOption(sequence)
  const save = page.waitForResponse(response => new URL(response.url()).pathname === '/api/v2/genotyping/genome-maps/managed')
  await page.getByRole('button', { name: 'Create Map', exact: true }).click()
  const saved = await save
  expect(saved.ok()).toBeTruthy()
  const { id: map } = await saved.json()
  const created = page.getByRole('region', { name: 'Browser physical map', exact: true })
  await expect(created.getByRole('link', { name: 'Open map report', exact: true })).toHaveAttribute('href', report)
  await expect(created.getByText(digest, { exact: true })).toBeVisible()
  await created.getByRole('link', { name: 'View Markers' }).click()
  await expect(page).toHaveURL(new RegExp(map))
  await page.getByLabel('Linkage group', { exact: true }).selectOption('chr01')
  await page.getByLabel('Variant ID', { exact: true }).fill(state.maps.variant)
  await page.getByLabel('Position (bp)', { exact: true }).fill('500')
  const recorded = page.waitForResponse(response => new URL(response.url()).pathname === `/api/v2/genotyping/genome-maps/${map}/marker-positions`)
  await page.getByRole('button', { name: 'Record marker position', exact: true }).click()
  const response = await recorded
  expect(response.ok()).toBeTruthy()
  expect(await response.json()).toMatchObject({ map_id: map, variant_id: state.maps.variant, position: 500, unit: 'bp' })
  await expect(page.getByRole('status').filter({ hasText: 'Marker position saved.' })).toBeVisible()
  await page.reload()
  await expect(page.getByRole('cell', { name: '500 bp', exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('browser-recorded-marker.png'), animations: 'disabled' })
}

test('verifies matrix axes and exported genotype identities after restore', async ({ page, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  await signIn(page, state.owner, state.password)
  const fixture = state.dataset
  await page.goto('/variantsets')
  const card = page.getByRole('region', { name: fixture.title, exact: true })
  await expect(card).toContainText('4 variants · 3 samples · 11 calls')
  await expect(card).toContainText(fixture.assembly)
  await card.getByRole('button', { name: 'Review import receipt' }).click()
  await expect(card).toContainText(fixture.manifest)
  await expect(card).toContainText(state.owner)
  await card.screenshot({ path: info.outputPath('genotype-receipt-after-restart.png'), animations: 'disabled' })
  const matrixRequest = (url: URL) => url.pathname === '/brapi/v2/allelematrix' && url.searchParams.get('variantSetDbId') === fixture.id
  // Keep the mismatch in place across remounts until the operator explicitly retries.
  await page.route(matrixRequest, async route => {
      const response = await route.fetch()
      const json = await response.json()
      expect(json.result.callSetDbIds).toEqual(fixture.columns)
      json.result.callSetDbIds.reverse()
      await route.fulfill({ response, json })
    })
  await card.getByRole('link', { name: 'Open allele matrix' }).click()
  await expect(page).toHaveURL(new RegExp(fixture.id))
  const table = page.getByRole('table', { name: 'Genotype calls by variant and sample' })
  await expect(page.getByText(/Could not verify the dataset/)).toBeVisible()
  await expect(table).toHaveCount(0)
  await expect(page.getByRole('button', { name: /^Export page/ })).toHaveCount(0)
  await page.unroute(matrixRequest)
  await page.getByRole('button', { name: 'Retry matrix' }).click()
  await expect(table.getByRole('columnheader')).toHaveText(['Variant', ...fixture.samples])
  async function exportMatrix() {
    const download = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Export page JSON with IDs' }).click()
    const file = await download
    expect(file.suggestedFilename()).toBe('allele-matrix-page.json')
    return JSON.parse(await readFile(await file.path(), 'utf8'))
  }
  const full = await exportMatrix()
  expect(full.dataset).toMatchObject({
    variantSetDbId: fixture.id, referenceSetDbId: fixture.referenceSet,
    additionalInfo: { manifestSHA256: fixture.manifest, assemblyPUI: fixture.assembly },
  })
  expect(full.variantInterval).toBe('zero-based, half-open')
  expect(full.matrix.dataMatrices[0].dataMatrix).toEqual(fixture.oracle)
  expect(full.matrix.variantDbIds).toEqual(fixture.rows)
  expect(full.matrix.callSetDbIds).toEqual(fixture.columns)
  for (const [index, variantDbId] of fixture.rows.entries()) {
    expect(full.variants[index]).toMatchObject({
      variantDbId, referenceDbId: fixture.sequence, start: index * 10, end: index * 10 + 1,
      referenceBases: 'A', alternateBases: ['T', 'G'],
    })
  }
  for (const [index, sampleDbId] of fixture.sampleIds.entries()) {
    expect(full.samples[index]).toMatchObject({ sampleDbId, callSetDbId: fixture.columns[index], callSetName: fixture.samples[index] })
  }
  for (const [index, values] of fixture.oracle.entries()) {
    const row = table.getByRole('row').filter({ has: page.getByRole('rowheader', { name: `Plant marker ${index+1}`, exact: true }) })
    await expect(row.getByRole('cell')).toHaveText(values)
  }
  await page.screenshot({ path: info.outputPath('allele-matrix-after-restart.png'), animations: 'disabled' })
  await page.getByLabel('Page size per axis').selectOption('2')
  await expect(table.getByRole('columnheader')).toHaveText(['Variant', ...fixture.samples.slice(0,2)])
  await page.getByRole('button', { name: 'Next samples', exact: true }).click()
  await expect(table.getByRole('columnheader')).toHaveText(['Variant', fixture.samples[2]])
  await page.getByRole('button', { name: 'Next variants', exact: true }).click()
  await expect(table.getByRole('rowheader')).toHaveText(['Plant marker 3','Plant marker 4'])
  const paged = await exportMatrix()
  expect(paged.samples).toEqual(full.samples.slice(2))
  expect(paged.variants).toEqual(full.variants.slice(2))
  expect(paged.matrix.dataMatrices[0].dataMatrix).toEqual([['0/0'], ['2/2']])
  expect(paged.matrix.pagination).toMatchObject([
    { dimension: 'VARIANTS', page: 1, pageSize: 2 }, { dimension: 'CALLSETS', page: 1, pageSize: 2 },
  ])
  const download = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export page TSV', exact: true }).click()
  const file = await download
  expect(await readFile(await file.path(),'utf8')).toBe(`Variant\t${fixture.samples[2]}\nPlant marker 3\t0/0\nPlant marker 4\t2/2\n`)
})

test('rejects a marker on the wrong sequence and records it on the correct sequence', async ({ page, request, baseURL }, info) => {
  const statePath = process.env.BRAPI_REFERENCE_BROWSER_STATE
  test.skip(!statePath || !baseURL, 'Run the isolated BrAPI reference-browser harness')
  const state = JSON.parse(await readFile(statePath!, 'utf8')) as Fixture
  const fixture = state.exactMarkerReference
  await signIn(page, state.owner, state.password)
  await page.goto(`/markerpositions?map=${fixture.map}`)
  const submitPath = `/api/v2/genotyping/genome-maps/${fixture.map}/marker-positions`
  const markerResponse = () => page.waitForResponse(response => new URL(response.url()).pathname === submitPath)
  const group = page.getByLabel('Linkage group', { exact: true })
  const save = page.getByRole('button', { name: 'Record marker position', exact: true })
  await group.selectOption(fixture.wrong)
  await page.getByLabel('Variant ID', { exact: true }).fill(fixture.variant)
  await page.getByLabel('Position (bp)', { exact: true }).fill('11')
  const blocked = markerResponse()
  await save.click()
  expect((await blocked).status()).toBe(400)
  const error = page.getByRole('alert').filter({ hasText: 'Choose a linkage group on the variant’s registered reference sequence' })
  await expect(error).toBeVisible()
  await error.screenshot({ path: info.outputPath('mismatched-marker-reference.png'), animations: 'disabled' })
  await expect(page.getByRole('cell', { name: fixture.wrong, exact: true })).toHaveCount(0)

  await group.selectOption(fixture.correct)
  const recorded = markerResponse()
  await save.click()
  const saved = await recorded
  expect(saved.ok()).toBeTruthy()
  const authorization = await saved.request().headerValue('authorization')
  expect(authorization).toBeTruthy()
  await expect(page.getByText('Marker position saved.', { exact: true })).toBeVisible()
  await page.reload()
  const reloaded = await request.get('/brapi/v2/markerpositions', {
    headers: { authorization: authorization! },
    params: { mapDbId: fixture.map },
  })
  expect(reloaded.ok()).toBeTruthy()
  expect((await reloaded.json()).result.data).toContainEqual(expect.objectContaining({
    variantDbId: fixture.variant, linkageGroupName: fixture.correct, position: 11,
    additionalInfo: expect.objectContaining({ referenceDbId: fixture.sequence }),
  }))
  const row = page.getByRole('row').filter({ has: page.getByRole('cell', { name: '11 bp', exact: true }) })
  await expect(row).toContainText(fixture.correct)
  await row.screenshot({ path: info.outputPath('matching-marker-reference.png'), animations: 'disabled' })
})
