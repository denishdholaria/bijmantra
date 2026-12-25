import { cotton, cottonWorkbook, variableName } from './synthetic-cotton-fixture'
import { PINNED_ONTOLOGIES, pinnedOntologyUrl } from '../../../src/capabilities/plant-breeding/phenotyping/data/ontologyExplorer'
import { execFileSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { expect, test, type APIRequestContext, type Page, type TestInfo } from '@playwright/test'
import { createLinkedPilotRecords, pilotAccessionNumber, reconcileLinkedPilotRecords, type LinkedPilotState } from './linked-plant-sciences-fixture'
import { createExtendedPilotRecords, verifyExtendedPilotRecords, type ExtendedPilotState } from './extended-plant-sciences-fixture'

const layoutHeader = 'plot_name,accession_number,replicate,grid_row,grid_column\n'

type LayoutState = {
  owner: string
  tenant: string
  outsider: string
  study: string
  trial: string
  location: string
  season: string
  receipt: { id: string; plots: { id: string; name: string; accession_id: string; grid_position: { replicate: number; grid_row: number; grid_column: number } }[] }
}

async function verifyPlotLayout(request: APIRequestContext, owner: Headers, outsider: Headers, state: LayoutState) {
  const units = '/brapi/v2/observationunits'
  const collection = (await (await request.get(`${units}?studyDbId=${state.study}`, { headers: owner })).json()).result.data
  expect(collection).toHaveLength(5)
  expect(state.receipt.plots.map(plot => plot.name)).toEqual(['R1C1', 'R1C2', 'R2C1', 'R2C2'])
  for (const plot of state.receipt.plots) {
    const native = await request.get(`/api/v2/phenotyping/observation-units/${plot.id}`, { headers: owner })
    expect(await native.json()).toMatchObject(plot)
    const detail = await request.get(`${units}/${plot.id}`, { headers: owner })
    expect(detail.ok()).toBeTruthy()
    const result = (await detail.json()).result
    expect(result).toMatchObject({
      observationUnitDbId: plot.id, observationUnitName: plot.name, studyDbId: state.study, germplasmDbId: plot.accession_id,
      observationUnitPosition: {
        positionCoordinateX: String(plot.grid_position.grid_column), positionCoordinateXType: 'GRID_COL',
        positionCoordinateY: String(plot.grid_position.grid_row), positionCoordinateYType: 'GRID_ROW',
        observationLevelRelationships: [{ levelName: 'rep', levelCode: String(plot.grid_position.replicate) }],
      },
    })
    expect(collection).toContainEqual(result)
    expect((await request.get(`${units}/${plot.id}`, { headers: outsider })).status()).toBe(404)
  }
  const out = await request.get(`${units}?studyDbId=${state.study}`, { headers: outsider })
  expect((await out.json()).result.data).toEqual([])
  const study = await request.get(`/brapi/v2/studies/${state.study}`, { headers: owner })
  expect((await study.json()).result).toMatchObject({
    trialDbId: state.trial, locationDbId: state.location, seasons: [state.season], layoutRefs: ['original study notes'],
  })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT cardinality(b.plot_ids), b.actor_subject=u.id::text, b.recorded_at IS NOT NULL
    FROM plot_layout_batches b JOIN users u ON u.email='${state.owner}' WHERE b.id='${state.receipt.id}'; ROLLBACK;`)).toBe('4|t|t')
}

test('imports an atomic plot layout from the study field tab', async ({ page, request }, info) => {
  const password = process.env.BREEDING_LAYOUT_PASSWORD ?? randomUUID()
  const account = async (label: string, member: boolean) => {
    const email = `${label}-${randomUUID()}@example.test`
    const tenant = randomUUID()
    const organization = randomUUID()
    expect((await request.post('/api/auth/register', { data: { email, password, name: label } })).ok()).toBeTruthy()
    if (member) {
      postgres(`BEGIN;
        INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
          VALUES ('${organization}', '${label}', 'local', '${organization}', '${tenant}', 'active');
        INSERT INTO memberships (id, user_id, organization_id, role, status)
          SELECT gen_random_uuid(), id, '${organization}', 'member', 'active' FROM users WHERE email='${email}';
        INSERT INTO membership_permissions (membership_id, permission)
          SELECT id, permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read'), ('germplasm:accession:write')) grants(permission)
          WHERE organization_id='${organization}'; COMMIT;`)
    }
    return { email, tenant, headers: await signIn(request, email, password) }
  }
  const owner = await account('layout-owner', true)
  const outsider = await account('layout-outsider', true)
  const unaffiliated = await account('layout-unaffiliated', false)
  async function register(path: string, data: object, headers = owner.headers) {
    const response = await request.post(`/api/v2/${path}`, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }
  const trial = await register('core/trials', { name: 'Layout trial', active: true })
  const otherTrial = await register('core/trials', { name: 'Other layout trial', active: true })
  const location = randomUUID()
  const season = randomUUID()
  postgres(`INSERT INTO locations (id, name) VALUES ('${location}', 'Layout site');
    INSERT INTO seasons (id, name, year) VALUES ('${season}', 'Layout season', 2026);`)
  const study = await register('core/studies', {
    name: 'Atomic layout study', code: 'LAYOUT-1', trial_id: trial, location_id: location, season_id: season, layout_refs: ['original study notes'],
  })
  const a = await register('seed-bank/accessions', { number: '0007', name: 'Layout accession A' })
  const b = await register('seed-bank/accessions', { number: '0008', name: 'Layout accession B' })
  const foreign = await register('seed-bank/accessions', { number: 'FOREIGN-ONLY' }, outsider.headers)
  postgres(`BEGIN; SET LOCAL app.current_tenant='${outsider.tenant}';
    INSERT INTO study_tenant_access (id,tenant_id,study_id,access_role) VALUES (gen_random_uuid(),'${outsider.tenant}','${study}','reader');
    COMMIT;
    BEGIN; SET LOCAL app.current_tenant='${owner.tenant}';
    DO $$ BEGIN
      INSERT INTO observation_units (id,tenant_id,study_id,name,accession_id)
        VALUES (gen_random_uuid(),'${owner.tenant}','${study}','Foreign accession','${foreign}');
      RAISE EXCEPTION 'Foreign accession reference was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END $$;
    ROLLBACK;`)
  const path = `/api/v2/phenotyping/studies/${study}/plot-layouts`
  const csv = layoutHeader + 'R1C1,0007,1,1,1\nR1C2,0008,1,1,2\nR2C1,0007,2,2,1\nR2C2,0008,2,2,2\n'
  const preview = (data: object, headers = owner.headers) => request.post(`${path}/preview`, { headers, data })
  const valid = { trial_id: trial, csv }
  const firstPreview = await preview(valid)
  expect(firstPreview.status()).toBe(200)
  expect((await firstPreview.json()).plots.map((plot: { accession_id: string }) => plot.accession_id)).toEqual([a, b, a, b])
  expect((await preview(valid, {})).status()).toBe(401)
  expect((await preview(valid, unaffiliated.headers)).status()).toBe(403)
  expect((await preview(valid, outsider.headers)).status()).toBe(404)
  expect((await request.post(`/api/v2/phenotyping/studies/${randomUUID()}/plot-layouts/preview`, { headers: owner.headers, data: valid })).status()).toBe(404)
  expect((await preview({ ...valid, trial_id: otherTrial })).status()).toBe(400)
  expect((await preview({ ...valid, csv: csv.replace('R1C2', 'r1c1') })).status()).toBe(400)
  expect((await preview({ ...valid, csv: csv.replace('2,2,2', '2,2,0') })).status()).toBe(400)
  expect((await preview({ ...valid, csv: csv.replace('2,2,2', '2,1,1') })).status()).toBe(400)
  expect((await preview({ ...valid, csv: csv.replace('0008', 'FOREIGN-ONLY') })).status()).toBe(400)
  const apply = (data: object, headers = owner.headers) => request.post(path, { headers, data })
  expect((await apply({ ...valid, request_id: randomUUID(), accession_ids: [b, a, b, a] })).status()).toBe(409)
  const conflicting = csv.replace('R2C2', 'Existing plot')
  expect((await preview({ ...valid, csv: conflicting })).status()).toBe(200)
  const manual = await register('phenotyping/observation-units', { name: 'Existing plot', study_id: study, accession_id: b })
  const rejectedId = randomUUID()
  expect((await apply({ trial_id: trial, csv: conflicting, request_id: rejectedId, accession_ids: [a, b, a, b] })).status()).toBe(409)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${owner.tenant}';
    SELECT id FROM observation_units WHERE study_id='${study}';
    SELECT count(*) FROM plot_layout_batches WHERE id='${rejectedId}'; ROLLBACK;`)).toBe(`${manual}\n0`)

  await signInThroughBrowser(page, owner.email, password)
  await page.goto(`/studies/${study}?view=field`)
  await page.getByLabel('Plot layout CSV').setInputFiles({ name: 'plots.csv', mimeType: 'text/csv', buffer: Buffer.from(csv) })
  await page.getByRole('button', { name: 'Preview Layout' }).click()
  await expect(page.getByRole('table', { name: 'Plot layout preview' }).getByText('R2C2', { exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('plot-layout-preview.png'), animations: 'disabled' })
  const write = page.waitForResponse(response => new URL(response.url()).pathname === path && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Import Layout', exact: true }).click()
  const saved = await write
  expect(saved.status()).toBe(201)
  const receipt = await saved.json()
  const input = saved.request().postDataJSON()
  await expect(page.getByText('4 plots imported.', { exact: true })).toBeVisible()
  const retries = await Promise.all([apply(input), apply(input)])
  for (const retry of retries) {
    expect(retry.status()).toBe(200)
    expect(await retry.json()).toMatchObject({ id: receipt.id, plots: receipt.plots, replayed: true })
  }
  expect((await apply({ ...input, csv: csv.replace('R2C2', 'Other label') })).status()).toBe(409)
  expect((await apply(input, outsider.headers)).status()).toBe(404)
  const otherStudy = await register('core/studies', { name: 'Other grid study', trial_id: otherTrial })
  const concurrentInput = {
    request_id: randomUUID(), trial_id: otherTrial, csv: layoutHeader + 'Other plot,0007,1,1,1\n', accession_ids: [a],
  }
  const concurrent = await Promise.all([0, 1].map(() => request.post(`/api/v2/phenotyping/studies/${otherStudy}/plot-layouts`, {
    headers: owner.headers, data: concurrentInput,
  })))
  expect(concurrent.map(result => result.status()).sort()).toEqual([200, 201])
  const [one, two] = await Promise.all(concurrent.map(result => result.json()))
  expect(one.plots).toEqual(two.plots)
  const competingLayouts = await Promise.all([
    'Left A,0007,1,2,1\nLeft B,0007,1,2,2\n',
    'Right A,0007,1,2,2\nRight B,0007,1,2,1\n',
  ].map(rows => request.post(`/api/v2/phenotyping/studies/${otherStudy}/plot-layouts`, {
    headers: owner.headers,
    data: { request_id: randomUUID(), trial_id: otherTrial, csv: layoutHeader + rows, accession_ids: [a, a] },
  })))
  expect(competingLayouts.map(result => result.status()).sort()).toEqual([201, 409])
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${owner.tenant}';
    SELECT count(*) FROM plot_layout_batches WHERE study_id='${study}';
    SELECT count(*) FROM observation_units WHERE study_id='${study}'; ROLLBACK;`)).toBe('1\n5')
  expect(postgres(`SELECT NOT has_table_privilege(current_user,'plot_layout_batches','UPDATE')
    AND NOT has_table_privilege(current_user,'plot_layout_batches','DELETE');`)).toBe('t')
  const state: LayoutState = { owner: owner.email, tenant: owner.tenant, outsider: outsider.email, study, trial, location, season, receipt }
  await verifyPlotLayout(request, owner.headers, outsider.headers, state)
  if (process.env.BREEDING_LAYOUT_STATE) {
    await writeFile(process.env.BREEDING_LAYOUT_STATE, JSON.stringify(state), { mode: 0o600 })
  }
})

test('reads layout after API restart', async ({ request }) => {
  const statePath = process.env.BREEDING_LAYOUT_STATE
  const password = process.env.BREEDING_LAYOUT_PASSWORD
  if (!statePath || !password) {
    test.skip(true, 'Requires the layout restart harness')
    return
  }
  const state: LayoutState = JSON.parse(await readFile(statePath, 'utf8'))
  const owner = await signIn(request, state.owner, password)
  const outsider = await signIn(request, state.outsider, password)
  await verifyPlotLayout(request, owner, outsider, state)
})

type Headers = Record<string, string>

test('records plant height with a standardized variable', async ({ page, request }, info) => {
  const password = randomUUID()
  async function account(label: string) {
    const email = `${label}-${randomUUID()}@example.test`
    const tenant = randomUUID()
    const organization = randomUUID()
    expect((await request.post('/api/auth/register', { data: { email, password, name: label } })).ok()).toBeTruthy()
    postgres(`BEGIN;
      INSERT INTO organizations (id,name,external_issuer,external_org_id,tenant_id,status)
        VALUES ('${organization}','${label}','local','${organization}','${tenant}','active');
      INSERT INTO memberships (id,user_id,organization_id,role,status)
        SELECT gen_random_uuid(),id,'${organization}','member','active' FROM users WHERE email='${email}';
      INSERT INTO membership_permissions (membership_id,permission)
        SELECT id,permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read'),('germplasm:accession:write')) grants(permission)
        WHERE organization_id='${organization}'; COMMIT;`)
    return { email, tenant, headers: await signIn(request, email, password) }
  }
  const owner = await account('variable-owner')
  const outsider = await account('variable-outsider')
  const definitions = '/api/v2/phenotyping/standard-variables'
  const fields = '/api/v2/phenotyping/field-traits'
  const observations = '/api/v2/phenotyping/observations'
  async function register(path: string, data: object, headers = owner.headers) {
    const response = await request.post(path, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }
  const trait = await register('/api/v2/phenotyping/traits', { name: 'Plant height', description: 'Vertical height of the upright plant' })
  const methodName = 'Soil surface to highest vegetative point'
  const method = await register('/api/v2/phenotyping/methods', { name: methodName, description: 'Measure the upright plant with a ruler from the local soil surface to its highest living vegetative point without straightening it.' })
  const scale = await register('/api/v2/phenotyping/scales', { name: 'Centimetres', data_type: 'Numerical', unit: 'cm' })
  const definition = { name: 'Plant height · ruler · cm', trait_id: trait, method_id: method, scale_id: scale }
  const variable = await register(definitions, definition)
  expect((await request.post(definitions, { headers: owner.headers, data: { ...definition, method_id: randomUUID() } })).status()).toBe(400)
  expect((await request.post(definitions, { headers: owner.headers, data: { ...definition, scale_id: randomUUID() } })).status()).toBe(400)
  expect((await request.get(`${definitions}/${variable}`, { headers: outsider.headers })).status()).toBe(404)
  const cm = await register(fields, { name: 'Plant height field', unit: 'cm' })
  const mm = await register(fields, { name: 'Plant height millimetres', unit: 'mm' })
  const otherField = await register(fields, { name: 'Foreign plant height', unit: 'cm' }, outsider.headers)
  const map = (field: string, headers = owner.headers) => request.post(`${fields}/${field}/variable`, { headers, data: { variable_id: variable } })
  expect((await map(mm)).status()).toBe(400)
  expect((await map(otherField, outsider.headers)).status()).toBe(404)
  const trial = await register('/api/v2/core/trials', { name: 'Variable trial', active: true })
  const study = await register('/api/v2/core/studies', { name: 'Variable study', code: 'VARS', trial_id: trial })
  grantStudyEditor(owner.email, owner.tenant, study)
  const accession = await register('/api/v2/seed-bank/accessions', { number: 'VAR-001' })
  const plot = await register('/api/v2/phenotyping/observation-units', { name: 'Height plot', study_id: study, accession_id: accession })
  const legacyInput = { request_id: randomUUID(), field_trait_id: cm, observation_unit_id: plot, value: '20.00' }
  const legacy = await register(observations, legacyInput)
  await signInThroughBrowser(page, owner.email, password)
  await page.goto(`/studies/${study}?view=field&plot=${plot}`)
  await page.getByLabel('Trait', { exact: true }).selectOption(cm)
  await expect(page.getByText('This trait is unmapped.', { exact: false })).toBeVisible()
  await page.getByText('Standard observation variables', { exact: true }).click()
  await page.getByRole('button', { name: 'Define Variable' }).click()
  await page.getByLabel('Variable name', { exact: true }).fill(definition.name)
  await page.getByLabel('Vocabulary trait', { exact: true }).selectOption(trait)
  await page.getByLabel('Measurement method', { exact: true }).selectOption(method)
  await page.getByLabel('Numerical scale', { exact: true }).selectOption(scale)
  const definitionReplay = page.waitForResponse(response => new URL(response.url()).pathname === definitions && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Variable' }).click()
  expect(await (await definitionReplay).json()).toMatchObject({ id: variable })
  await page.getByLabel('Unmapped field trait', { exact: true }).selectOption(cm)
  await page.getByLabel('Approved variable', { exact: true }).selectOption(variable)
  const mappingResponse = page.waitForResponse(response => new URL(response.url()).pathname === `${fields}/${cm}/variable`)
  await page.getByRole('button', { name: 'Link Variable' }).click()
  const mapping = await mappingResponse
  expect(mapping.ok()).toBeTruthy()
  expect(await mapping.json()).toMatchObject({ id: cm, unit: 'cm', variable: { id: variable, unit: 'cm', method_name: methodName } })
  await expect(page.getByText('Variable linked for new readings.', { exact: true })).toBeVisible()
  await page.getByText('Standard observation variables', { exact: true }).click()
  expect((await map(cm)).ok()).toBeTruthy()
  const replay = await request.post(observations, { headers: owner.headers, data: legacyInput })
  expect(replay.ok()).toBeTruthy()
  expect(await replay.json()).toMatchObject({ id: legacy, variable_id: null, value: '20.00', unit: 'cm' })
  expect((await request.post(observations, { headers: owner.headers, data: { ...legacyInput, request_id: randomUUID(), unit: 'mm' } })).status()).toBe(400)
  expect((await request.post(observations, { headers: outsider.headers, data: { variable_id: variable, value: '10' } })).status()).toBe(404)

  await expect(page.getByText(methodName, { exact: true })).toBeVisible()
  await page.getByLabel('Value (cm)', { exact: true }).fill('24.5')
  const created = page.waitForResponse(response => new URL(response.url()).pathname === observations && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Measurement', exact: true }).click()
  const saved = await created
  expect(saved.ok()).toBeTruthy()
  const first = await saved.json()
  expect(first).toMatchObject({ variable_id: variable, value: '24.5', unit: 'cm' })
  const batch = await request.post(`${observations}/batch`, { headers: owner.headers, data: {
    request_id: randomUUID(), study_id: study, rows: [{ observation_unit_id: plot, field_trait_id: cm, value: '26' }],
  } })
  expect(batch.ok()).toBeTruthy()
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${owner.tenant}';
    SELECT value,unit,coalesce(variable_id::text,'legacy') FROM observations WHERE observation_unit_id='${plot}' ORDER BY value;
    ROLLBACK;`)).toBe(`20.00|cm|legacy\n24.5|cm|${variable}\n26|cm|${variable}`)
  const collection = await request.get(`${observations}?observation_unit_id=${plot}`, { headers: owner.headers })
  expect(collection.ok()).toBeTruthy()
  const recorded: { id: string; value: string; variable_id: string | null; unit: string }[] = await collection.json()
  const savedMeasurements = recorded.filter(item => item.value === '24.5' || item.value === '26')
  expect(savedMeasurements.map(item => item.value).sort()).toEqual(['24.5', '26'])
  for (const measurement of savedMeasurements) {
    expect(measurement).toMatchObject({ variable_id: variable, unit: 'cm' })
    const brapi = await request.get(`/brapi/v2/observations/${measurement.id}`, { headers: owner.headers })
    expect(brapi.ok()).toBeTruthy()
    expect((await brapi.json()).result).toMatchObject({ observationVariableDbId: variable, value: measurement.value, unit: 'cm' })
  }
  const detail = await request.get(`/brapi/v2/variables/${variable}`, { headers: owner.headers })
  expect((await detail.json()).result).toMatchObject({ observationVariableDbId: variable, trait: { traitDbId: trait },
    method: { methodDbId: method }, scale: { scaleDbId: scale, units: 'cm', dataType: 'Numerical' } })
  expect((await request.get(`/brapi/v2/variables/${variable}`, { headers: outsider.headers })).status()).toBe(404)
  const correct = (id: string, value: string) => request.post(`${observations}/${id}/corrections`, {
    headers: owner.headers, data: { request_id: randomUUID(), expected_revision: 0, observation_unit_id: plot,
      field_trait_id: cm, value, reason: 'Rechecked the fixture field notes' },
  })
  const revised = await correct(first.id, '24.6')
  expect(revised.ok()).toBeTruthy()
  expect(await revised.json()).toMatchObject({ id: first.id, variable_id: variable, unit: 'cm', revision: 1 })
  const historical = await correct(legacy, '20.10')
  expect(historical.ok()).toBeTruthy()
  expect(await historical.json()).toMatchObject({ id: legacy, variable_id: null, unit: 'cm', revision: 1 })
  const history = await request.get(`${observations}/${legacy}/corrections`, { headers: owner.headers })
  expect(await history.json()).toMatchObject([{ before: { value: '20.00', unit: 'cm', variable_id: null },
    after: { value: '20.10', unit: 'cm', variable_id: null }, reason: 'Rechecked the fixture field notes' }])
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${owner.tenant}';
    SELECT count(*) FROM observations WHERE observation_unit_id='${plot}' AND variable_id IS NULL;
    SELECT count(*) FROM field_trait_variables f JOIN users u ON f.actor_subject=u.id::text
      WHERE f.field_trait_id='${cm}' AND u.email='${owner.email}' AND f.recorded_at IS NOT NULL; ROLLBACK;`)).toBe('1\n1')
  expect(postgres(`SELECT NOT has_table_privilege(current_user,'field_trait_variables','UPDATE')
    AND NOT has_table_privilege(current_user,'variables','DELETE')
    AND NOT has_table_privilege(current_user,'scales','UPDATE');`)).toBe('t')
  await page.getByText(methodName, { exact: true }).scrollIntoViewIfNeeded()
  await page.screenshot({ path: info.outputPath('plant-height-standard-variable.png'), animations: 'disabled' })
})

function postgres(sql: string) {
  const url = new URL(process.env.BREEDING_ISOLATION_DATABASE_URL ?? '')
  const database = decodeURIComponent(url.pathname.slice(1))
  if (!['localhost', '127.0.0.1'].includes(url.hostname) || !/^aum_breeding_isolation_[a-z0-9_]+$/.test(database)) {
    throw new Error('Use a dedicated local aum_breeding_isolation_* PostgreSQL database.')
  }
  return execFileSync('psql', ['-XqAt', '-v', 'ON_ERROR_STOP=1'], {
    input: sql,
    encoding: 'utf8',
    env: {
      ...process.env,
      PGHOST: url.hostname,
      PGPORT: url.port || '5432',
      PGDATABASE: database,
      PGUSER: decodeURIComponent(url.username),
      PGPASSWORD: decodeURIComponent(url.password),
    },
  }).trim()
}

async function signIn(request: APIRequestContext, email: string, password: string): Promise<Headers> {
  const response = await request.post('/api/auth/login', { form: { username: email, password } })
  expect(response.ok()).toBeTruthy()
  return { Authorization: 'Bearer ' + (await response.json()).access_token }
}

async function signInThroughBrowser(page: Page, email: string, password: string) {
  await page.goto('/login')
  await page.locator('input[type=email]').fill(email)
  await page.locator('input[type=password]').fill(password)
  const login = page.waitForResponse(response => new URL(response.url()).pathname === '/api/auth/login')
  await page.locator('button[type=submit]').click()
  expect((await login).ok()).toBeTruthy()
  await page.waitForURL(/\/(gateway|dashboard)(?:[/?#]|$)/)
}

const upgradeAccessionNumber = '000731'
const upgradePui = 'https://example.test/plant-sciences-upgrade/passport'
const upgradeCorrectionReason = 'Rechecked the original field notes'

interface UpgradeState {
  reviewer: string
  outsider: string
  tenant: string
  accession: string
  passportBatch: string
  passportActor: string
  passportTime: number
  priorExport: { id: string; digest: string; receipt: Record<string, unknown> }
  program: string
  trial: string
  study: string
  plot: string
  variable: string
  observation: string
  correction: unknown
  plate: string
  sample: string
}

test('creates linked records on the earlier release', async ({ request }) => {
  const { BREEDING_UPGRADE_STATE: path, BREEDING_UPGRADE_PASSWORD: password } = process.env
  test.skip(!path || !password, 'Requires the isolated database upgrade rehearsal')
  expect(postgres("SELECT to_regclass('accession_passport_reads') IS NULL AND to_regclass('plate_submission_manifests') IS NULL;")).toBe('t')

  const primary = { organization: randomUUID(), tenant: randomUUID(), label: 'Upgrade organization' }
  const foreign = { organization: randomUUID(), tenant: randomUUID(), label: 'Other upgrade organization' }
  const recorder = 'upgrade-recorder@example.test'
  const reviewer = 'upgrade-reviewer@example.test'
  const outsider = 'upgrade-outsider@example.test'
  for (const email of [recorder, reviewer, outsider]) {
    const response = await request.post('/api/auth/register', { data: { email, password, name: email } })
    expect(response.ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${primary.organization}', '${primary.label}', 'local', '${primary.organization}', '${primary.tenant}', 'active'),
           ('${foreign.organization}', '${foreign.label}', 'local', '${foreign.organization}', '${foreign.tenant}', 'active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${primary.organization}'::uuid, 'member', 'active' FROM users WHERE email IN ('${recorder}', '${reviewer}')
    UNION ALL SELECT gen_random_uuid(), id, '${foreign.organization}'::uuid, 'member', 'active' FROM users WHERE email = '${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, permission FROM memberships
    CROSS JOIN (VALUES ('germplasm:accession:read'), ('genotyping.read')) AS grants(permission);
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, permission FROM memberships m JOIN users u ON u.id = m.user_id
    CROSS JOIN (VALUES ('germplasm:accession:write'), ('genotyping.write')) AS grants(permission)
    WHERE u.email = '${recorder}';
    COMMIT;`)
  const headers = await signIn(request, recorder, password!)
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2/${path}`, { headers, data })
    expect(response.ok(), `${path} returned ${response.status()} ${await response.text()}`).toBeTruthy()
    return (await response.json()).id as string
  }
  const accession = await create('seed-bank/accessions', { number: upgradeAccessionNumber, name: 'Upgrade accession' })
  const imported = await request.post('/api/v2/seed-bank/accessions/passports/import?mode=enrich', {
    headers: { ...headers, 'Content-Type': 'text/csv' },
    data: `number,name,common_crop_name,germplasm_pui\n${upgradeAccessionNumber},,Rice,${upgradePui}\n`,
  })
  expect(imported.status(), await imported.text()).toBe(201)
  const { batch_id: passportBatch } = await imported.json()
  const [passportActor, passportTime] = postgres(`BEGIN; SET LOCAL app.current_tenant='${primary.tenant}';
    SELECT actor_subject, floor(extract(epoch FROM recorded_at) * 1000)
    FROM accession_passport_imports WHERE id='${passportBatch}'; ROLLBACK;`).split('|')
  expect(passportActor).toBeTruthy()
  expect(Number(passportTime)).toBeGreaterThan(0)
  const exportPath = '/api/v2/seed-bank/accessions/passports/export'
  const exported = await request.get(exportPath, { headers })
  expect(exported.status()).toBe(200)
  const priorExportId = exported.headers()['x-passport-export-id']
  expect(priorExportId).toMatch(/^[0-9a-f-]{36}$/)
  const priorExport = {
    id: priorExportId,
    digest: createHash('sha256').update(await exported.body()).digest('hex'),
    receipt: JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${primary.tenant}';
      SELECT to_jsonb(e) FROM accession_passport_exports e WHERE id='${priorExportId}'; ROLLBACK;`)),
  }
  const program = await create('core/programs', { name: 'Upgrade breeding program' })
  const trial = await create('core/trials', { name: 'Upgrade trial', program_id: program })
  const study = await create('core/studies', { name: 'Upgrade study', trial_id: trial })
  const plot = await create('phenotyping/observation-units', { name: 'Upgrade plot A', study_id: study, accession_id: accession })
  const trait = await create('phenotyping/traits', { name: 'Plant height' })
  const method = await create('phenotyping/methods', { name: 'Vertical ruler measurement' })
  const scale = await create('phenotyping/scales', { name: 'cm', data_type: 'Numerical', unit: 'cm' })
  const variable = await create('phenotyping/standard-variables', { name: 'Plant height', trait_id: trait, method_id: method, scale_id: scale })
  const fieldTrait = await create('phenotyping/field-traits', { name: 'Plant height', unit: 'cm' })
  const linked = await request.post(`/api/v2/phenotyping/field-traits/${fieldTrait}/variable`, { headers, data: { variable_id: variable } })
  expect(linked.status(), await linked.text()).toBe(200)
  const reading = await request.post('/brapi/v2/observations', {
    headers: { ...headers, 'Idempotency-Key': randomUUID() },
    data: [{ studyDbId: study, observationUnitDbId: plot, observationVariableDbId: variable, value: '75' }],
  })
  expect(reading.status(), await reading.text()).toBe(200)
  const observation = (await reading.json()).result.data[0].observationDbId
  const historyUrl = `/api/v2/phenotyping/observations/${observation}/corrections`
  const corrected = await request.post(historyUrl, {
    headers, data: { request_id: randomUUID(), expected_revision: 0, observation_unit_id: plot,
      field_trait_id: fieldTrait, value: '75.5', reason: upgradeCorrectionReason },
  })
  expect(corrected.status(), await corrected.text()).toBe(200)
  const correction = await (await request.get(historyUrl, { headers })).json()
  expect(correction).toEqual([expect.objectContaining({ reason: upgradeCorrectionReason })])

  const plate = await create('genotyping/plates', { name: 'Upgrade plate', plate_format: 'PLATE_96', sample_type: 'DNA' })
  const samples = await request.post('/brapi/v2/samples', {
    headers, data: [{ sampleName: 'Upgrade sample', sampleType: 'DNA', germplasmDbId: accession, observationUnitDbId: plot }],
  })
  expect(samples.status(), await samples.text()).toBe(200)
  const sample = (await samples.json()).result.data[0].sampleDbId
  const assigned = await request.post(`/api/v2/genotyping/plates/${plate}/wells`, {
    headers, data: { well: 'A1', sample_id: sample, request_id: randomUUID() },
  })
  expect(assigned.status(), await assigned.text()).toBe(200)
  expect(await assigned.json()).toMatchObject({ well: 'A1', accession_id: accession, sample_id: sample })
  const state: UpgradeState = { reviewer, outsider, tenant: primary.tenant, accession, passportBatch, passportActor,
    passportTime: Number(passportTime), priorExport, program, trial, study, plot, variable, observation, correction, plate, sample }
  await writeFile(path!, JSON.stringify(state))
})

test('reconciles the historical records after the database upgrade', async ({ page, request }, info) => {
  const { BREEDING_UPGRADE_STATE: path, BREEDING_UPGRADE_PASSWORD: password } = process.env
  test.skip(!path || !password, 'Requires the isolated database upgrade rehearsal')
  const state: UpgradeState = JSON.parse(await readFile(path!, 'utf8'))
  expect(postgres(`SELECT current_database(), current_user, NOT rolsuper AND NOT rolbypassrls,
    (SELECT NOT datallowconn FROM pg_database WHERE datname='aum_breeding_isolation_assurance')
    FROM pg_roles WHERE rolname=current_user;`)).toBe('aum_breeding_isolation_upgrade_restore|aum_runtime|t|t')
  expect(postgres(`SELECT count(*) FROM pg_class WHERE oid IN (
    'accession_passport_imports'::regclass, 'field_measurement_corrections'::regclass, 'plate_well_assignments'::regclass)
    AND relrowsecurity AND relforcerowsecurity AND has_table_privilege(oid, 'SELECT')
    AND has_table_privilege(oid, 'INSERT') AND NOT has_any_column_privilege(oid, 'UPDATE')
    AND NOT has_table_privilege(oid, 'DELETE, TRUNCATE');`)).toBe('3')
  expect(postgres(`SELECT count(*) FROM accessions;
    SELECT count(*) FROM observations WHERE id='${state.observation}';
    SELECT count(*) FROM plate_well_assignments;`)).toBe('0\n0\n0')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*) FROM accessions WHERE id='${state.accession}' AND number='${upgradeAccessionNumber}';
    SELECT count(*) FROM observations WHERE id='${state.observation}' AND observation_unit_id='${state.plot}';
    SELECT count(*) FROM plate_well_assignments WHERE plate_id='${state.plate}' AND sample_id='${state.sample}';
    ROLLBACK;`)).toBe('1\n1\n1')
  const headers = await signIn(request, state.reviewer, password!)
  const denied = await signIn(request, state.outsider, password!)
  const previousExport = JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT to_jsonb(e) FROM accession_passport_exports e WHERE id='${state.priorExport.id}'; ROLLBACK;`))
  expect(previousExport).toEqual({ ...state.priorExport.receipt, csv_sha256: null })
  const exported = await request.get('/api/v2/seed-bank/accessions/passports/export', { headers })
  expect(exported.status()).toBe(200)
  expect(exported.headers()['x-passport-export-sha256']).toBe(state.priorExport.digest)
  expect(createHash('sha256').update(await exported.body()).digest('hex')).toBe(state.priorExport.digest)
  const projections = [
    [`germplasm/${state.accession}`, { germplasmDbId: state.accession, accessionNumber: upgradeAccessionNumber, germplasmPUI: upgradePui }],
    [`programs/${state.program}`, { programDbId: state.program }],
    [`trials/${state.trial}`, { trialDbId: state.trial, programDbId: state.program }],
    [`studies/${state.study}`, { studyDbId: state.study, trialDbId: state.trial }],
    [`observationunits/${state.plot}`, { observationUnitDbId: state.plot, germplasmDbId: state.accession, studyDbId: state.study }],
    [`observations/${state.observation}`, { observationDbId: state.observation, observationUnitDbId: state.plot,
      observationVariableDbId: state.variable, value: '75.5', unit: 'cm' }],
    [`samples/${state.sample}`, { sampleDbId: state.sample, germplasmDbId: state.accession,
      observationUnitDbId: state.plot, plateDbId: state.plate, well: 'A1' }],
  ] as const
  for (const [service, expected] of projections) {
    const response = await request.get(`/brapi/v2/${service}`, { headers })
    expect(response.status(), service).toBe(200)
    expect((await response.json()).result).toMatchObject(expected)
    expect((await request.get(`/brapi/v2/${service}`, { headers: denied })).status(), service).toBe(404)
  }
  const originalHistory = await request.get(`/api/v2/phenotyping/observations/${state.observation}/corrections`, { headers })
  expect(originalHistory.status()).toBe(200)
  expect(await originalHistory.json()).toEqual(state.correction)
  const csv = await request.get(`/api/v2/genotyping/plates/${state.plate}/well-map.csv`, { headers })
  expect(csv.status()).toBe(200)
  expect((await csv.text()).trim().split(/\r?\n/)).toEqual([
    'well,sample_id,accession_id,revision', `A1,${state.sample},${state.accession},0`,
  ])
  await signInThroughBrowser(page, state.reviewer, password!)
  await page.goto(`/seed-bank/accessions/${state.accession}`)
  await expect(page.getByRole('heading', { name: upgradeAccessionNumber })).toBeVisible()
  const attribution = page.getByRole('region', { name: 'Passport creation' })
  await expect(attribution.getByText(state.passportActor, { exact: true })).toBeVisible()
  await expect(attribution.getByText(state.passportBatch, { exact: true })).toBeVisible()
  expect(Date.parse((await attribution.locator('time').getAttribute('datetime'))!)).toBe(state.passportTime)
  await page.screenshot({ path: info.outputPath('restored-legacy-passport.png'), animations: 'disabled' })
  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  const reading = page.getByRole('listitem').filter({ hasText: 'Plant height · 75.5 cm' })
  await expect(reading).toBeVisible()
  await reading.getByRole('button', { name: 'History', exact: true }).click()
  await expect(page.getByRole('region', { name: 'Correction history' })).toContainText(upgradeCorrectionReason)
  await page.screenshot({ path: info.outputPath('restored-legacy-fieldbook.png'), animations: 'disabled' })
})

const observedTime = '2026-11-26T09:15:00+01:00'
const eventName = 'Soil temperature reading'

interface PlotImageState {
  writer: string
  reader: string
  outsider: string
  tenant: string
  study: string
  plot: string
  image: string
  requestId: string
  pendingKey: string
  actor: string
  plotEvent: PlotEventState
  uploadedAt?: number
  brapiReadReceipts?: { list: string; detail: string }
}

const imageSource = 'Synthetic field camera'

function imageCollection(study: string, plot: string) {
  return `/api/v2/phenotyping/studies/${study}/plots/${plot}/images`
}

function brapiImageMetadataReadCount(tenant: string) {
  return Number(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plot_image_metadata_reads WHERE source IN ('brapi_list','brapi_detail'); ROLLBACK;`))
}

function expectPlotImageMetadataReceipt(state: PlotImageState, id: string, source: string) {
  expect(id).toMatch(/^[a-f0-9-]{36}$/)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT r.source,r.actor_issuer,r.image_ids[1],cardinality(r.image_ids),r.recorded_at IS NOT NULL
      FROM plot_image_metadata_reads r JOIN users u ON u.id::text=r.actor_subject
      WHERE r.id='${id}' AND u.email='${state.reader}'; ROLLBACK;`))
    .toBe(`${source}|local|${state.image}|1|t`)
}

async function verifyBrApiPlotImages(request: APIRequestContext, state: PlotImageState, password: string, bytes: number) {
  const headers = await signIn(request, state.reader, password)
  const outsider = await signIn(request, state.outsider, password)
  const collection = '/brapi/v2/images'
  const detailPath = `${collection}/${state.image}`
  const before = brapiImageMetadataReadCount(state.tenant)
  const discovery = await request.get('/brapi/v2/serverinfo')
  expect(discovery.status()).toBe(200)
  const serverInfo = await discovery.json()
  expect(serverInfo.result.calls.filter((call: { service: string }) => call.service.startsWith('images'))).toEqual([
    expect.objectContaining({ service: 'images', methods: ['GET'] }),
    expect.objectContaining({ service: 'images/{imageDbId}', methods: ['GET'] }),
  ])
  const list = await request.get(collection, { headers, params: { observationUnitDbId: state.plot, pageSize: 1 } })
  expect(list.status()).toBe(200)
  const details = await request.get(detailPath, { headers })
  expect(details.status()).toBe(200)
  const projection = {
    imageDbId: state.image, observationUnitDbId: state.plot, mimeType: 'image/png',
    imageWidth: 1, imageHeight: 1, imageFileSize: bytes,
  }
  const collectionPayload = await list.json()
  const detailPayload = await details.json()
  expect(collectionPayload.result.data).toEqual([projection])
  expect(collectionPayload.metadata.pagination).toEqual({ currentPage: 0, pageSize: 1, totalCount: 1, totalPages: 1 })
  expect(detailPayload.result).toEqual(projection)
  const filtered = await request.get(collection, { headers, params: { imageDbId: state.image, page: 1, pageSize: 1 } })
  expect(await filtered.json()).toMatchObject({
    result: { data: [] }, metadata: { pagination: { currentPage: 1, pageSize: 1, totalCount: 1, totalPages: 1 } },
  })
  for (const response of [list, details]) expect(response.headers()['cache-control']).toBe('no-store')
  const receipts = {
    list: list.headers()['x-plot-image-metadata-read-id'],
    detail: details.headers()['x-plot-image-metadata-read-id'],
  }
  expectPlotImageMetadataReceipt(state, receipts.list, 'brapi_list')
  expectPlotImageMetadataReceipt(state, receipts.detail, 'brapi_detail')
  expect((await request.head(detailPath, { headers })).headers()['x-plot-image-metadata-read-id']).toBeUndefined()
  const foreign = await request.get(collection, { headers: outsider, params: { imageDbId: state.image } })
  expect(foreign.status()).toBe(200)
  expect((await foreign.json()).result.data).toEqual([])
  expect((await request.get(detailPath, { headers: outsider })).status()).toBe(404)
  expect((await request.get(detailPath)).status()).toBe(401)
  expect((await request.get(collection, { headers, params: { imageDbId: 'invalid' } })).status()).toBe(400)
  expect((await request.get(collection, { headers, params: { imageName: 'unsupported filter' } })).status()).toBe(400)
  expect((await request.post(collection, { headers, data: {} })).status()).toBe(501)
  expect(brapiImageMetadataReadCount(state.tenant)).toBe(before + 2)

  const schema = fileURLToPath(new URL('../../../scripts/assurance/brapi_pinned_schema.py', import.meta.url))
  execFileSync('python3', [schema, process.env.BREEDING_BRAPI_IMAGE_SPEC!], {
    input: JSON.stringify({ '/serverinfo': serverInfo, '/images': collectionPayload, '/images/{imageDbId}': detailPayload }),
  })
  return receipts
}

async function submitPlotImage(page: Page, pngPath: string) {
  const panel = page.getByRole('region', { name: 'Plot Images' })
  await panel.getByLabel('Capture source').fill(imageSource)
  await panel.getByLabel('PNG image').setInputFiles(pngPath)
  const saved = page.waitForResponse(response =>
    response.request().method() === 'POST' && new URL(response.url()).pathname.endsWith('/images'))
  await panel.getByRole('button', { name: 'Upload plot image' }).click()
  return saved
}

async function reopenPlotImageUpload(page: Page, state: PlotImageState, password: string) {
  await signInThroughBrowser(page, state.writer, password)
  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  await page.evaluate(({ pendingKey, requestId }) => sessionStorage.setItem(pendingKey, requestId), state)
}

type PlotImageReader = Pick<PlotImageState, 'tenant' | 'study' | 'plot' | 'image' | 'reader'>

function plotImageContentReadCount(state: PlotImageReader) {
  return Number(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*) FROM plot_image_content_reads WHERE image_id='${state.image}'; ROLLBACK;`))
}

function plotImageReadTime(state: PlotImageReader, receipt: string) {
  expect(receipt).toMatch(/^[a-f0-9-]{36}$/)
  const timestamp = postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT r.recorded_at::text FROM plot_image_content_reads r JOIN users u ON u.id::text=r.actor_subject
      WHERE r.id='${receipt}' AND r.image_id='${state.image}' AND r.actor_issuer='local'
        AND u.email='${state.reader}'; ROLLBACK;`)
  expect(timestamp).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}/)
  return timestamp
}

async function verifyPlotImageDownload(page: Page, request: APIRequestContext, info: TestInfo,
  state: PlotImageState, password: string, png: Buffer) {
  const collection = imageCollection(state.study, state.plot)
  const content = `${collection}/${state.image}/content`
  const reader = await signIn(request, state.reader, password)
  const outsider = await signIn(request, state.outsider, password)
  const list = await request.get(collection, { headers: reader })
  expect(list.status()).toBe(200)
  expect(list.headers()['cache-control']).toBe('no-store')
  expectPlotImageMetadataReceipt(state, list.headers()['x-plot-image-metadata-read-id'], 'native_plot')
  expect(await list.json()).toEqual([{
    id: state.image, study_id: state.study, observation_unit_id: state.plot, capture_source: imageSource,
    content_type: 'image/png', byte_length: png.length, width: 1, height: 1,
    sha256: createHash('sha256').update(png).digest('hex'),
    actor_issuer: 'local', actor_subject: state.actor, uploaded_at_ms: state.uploadedAt,
  }])
  expect((await request.get(collection, { headers: outsider })).status()).toBe(404)
  expect((await request.get(content, { headers: outsider })).status()).toBe(404)
  expect((await request.get(content)).status()).toBe(401)
  expect((await request.post(`${collection}?capture_source=${encodeURIComponent(imageSource)}`,
    { headers: { ...reader, 'Content-Type': 'image/png', 'Idempotency-Key': randomUUID() }, data: png })).status()).toBe(403)
  const priorReads = plotImageContentReadCount(state)
  await signInThroughBrowser(page, state.reader, password)
  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  const panel = page.getByRole('region', { name: 'Plot Images' })
  await expect(panel.getByText(imageSource, { exact: true })).toBeVisible()
  await expect(panel.getByRole('button', { name: 'Upload plot image' })).toHaveCount(0)
  await panel.getByText('Image record', { exact: true }).click()
  await expect(panel.getByText(state.image, { exact: true })).toBeVisible()
  await expect(panel.getByText(createHash('sha256').update(png).digest('hex'), { exact: true })).toBeVisible()
  await expect(panel.getByText('image/png', { exact: true })).toBeVisible()
  await panel.screenshot({ path: info.outputPath('plot-image-record.png'), animations: 'disabled' })
  await panel.getByText('Image record', { exact: true }).click()
  const responsePromise = page.waitForResponse(response => new URL(response.url()).pathname === content)
  const downloadedFile = page.waitForEvent('download')
  await panel.getByRole('button', { name: 'Download image' }).click()
  const response = await responsePromise
  expect(response.status()).toBe(200)
  expect(response.headers()['content-type']).toBe('image/png')
  expect(response.headers()['cache-control']).toBe('no-store')
  expect(await readFile(await (await downloadedFile).path())).toEqual(png)
  plotImageReadTime(state, response.headers()['x-plot-image-read-id'])
  expect(plotImageContentReadCount(state)).toBe(priorReads + 1)
  await panel.screenshot({ path: info.outputPath('plot-image-authorized-download.png'), animations: 'disabled' })
}

async function verifyPlotImagePreview(page: Page, info: TestInfo, state: PlotImageReader, png: Buffer, screenshot: string) {
  const content = `${imageCollection(state.study, state.plot)}/${state.image}/content`
  const preview = page.getByRole('button', { name: 'Preview image', exact: true })
  const dialog = page.getByRole('dialog', { name: 'Plot image preview' })
  const count = plotImageContentReadCount(state)
  await expect(preview).toBeVisible()
  const responsePromise = page.waitForResponse(response => new URL(response.url()).pathname === content)
  await preview.click()
  const response = await responsePromise
  expect(response.status()).toBe(200)
  const id = response.headers()['x-plot-image-read-id']
  const recordedAt = plotImageReadTime(state, id)
  expect(plotImageContentReadCount(state)).toBe(count + 1)
  const shown = dialog.getByRole('img', { name: imageSource })
  await expect(shown).toBeVisible()
  await expect.poll(() => shown.evaluate((element: HTMLImageElement) => [element.naturalWidth, element.naturalHeight])).toEqual([1, 1])
  const url = await shown.getAttribute('src')
  expect(url).toMatch(/^blob:/)
  expect(await page.evaluate(async (source) => {
    const blob = await fetch(source!)
    const digest = await crypto.subtle.digest('SHA-256', await blob.arrayBuffer())
    return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('')
  }, url)).toBe(createHash('sha256').update(png).digest('hex'))
  await dialog.screenshot({ path: info.outputPath(screenshot), animations: 'disabled' })
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(preview).toBeFocused()
  await expect.poll(() => page.evaluate(source => fetch(source!).then(() => true, () => false), url)).toBe(false)
  return { id, recordedAt }
}

async function verifyAlteredPlotImagePreview(page: Page, state: PlotImageReader, png: Buffer) {
  const content = `${imageCollection(state.study, state.plot)}/${state.image}/content`
  const preview = page.getByRole('button', { name: 'Preview image', exact: true })
  const dialog = page.getByRole('dialog', { name: 'Plot image preview' })
  const count = plotImageContentReadCount(state)
  const changed = Buffer.from(png)
  changed[changed.length - 1] ^= 1
  await page.route(url => url.pathname === content, route =>
    route.fulfill({ contentType: 'image/png', body: changed }), { times: 1 })
  await preview.click()
  await expect(dialog.getByRole('alert')).toHaveText('The image checksum did not match its saved metadata.')
  await expect(dialog.getByRole('img')).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  expect(plotImageContentReadCount(state)).toBe(count)
}

test('reserves a plot image when object storage denies the upload', async ({ page, request }, info) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password,
    BREEDING_PLOT_IMAGE_PNG: pngPath } = process.env
  test.skip(!statePath || !password || !pngPath, 'Requires the isolated plot image upload harness.')
  const writer = `image-writer-${randomUUID()}@example.test`
  const reader = `image-reader-${randomUUID()}@example.test`
  const outsider = `image-outsider-${randomUUID()}@example.test`
  const tenant = randomUUID()
  const otherTenant = randomUUID()
  const organization = randomUUID()
  const otherOrganization = randomUUID()
  for (const email of [writer, reader, outsider]) {
    expect((await request.post('/api/auth/register', { data: { email, password, name: 'Plot image fixture' } })).ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
      VALUES ('${organization}','Plot images','local','${organization}','${tenant}','active'),
             ('${otherOrganization}','Other plot images','local','${otherOrganization}','${otherTenant}','active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
      SELECT gen_random_uuid(), id, CASE WHEN email='${outsider}' THEN '${otherOrganization}'::uuid ELSE '${organization}'::uuid END,
        'member', 'active' FROM users WHERE email IN ('${writer}','${reader}','${outsider}');
    INSERT INTO membership_permissions (membership_id, permission)
      SELECT m.id, 'phenotyping:plot-image:read' FROM memberships m JOIN users u ON u.id=m.user_id
        WHERE u.email IN ('${writer}','${reader}','${outsider}')
      UNION ALL SELECT m.id, permission FROM memberships m JOIN users u ON u.id=m.user_id
        CROSS JOIN (VALUES ('phenotyping:plot-image:write'),('germplasm:accession:read'),('germplasm:accession:write')) grants(permission)
        WHERE u.email='${writer}'; COMMIT;`)
  const headers = await signIn(request, writer, password!)
  expect((await request.get('/brapi/v2/images', { headers })).status()).toBe(501)
  const defaultProfile = await request.get('/brapi/v2/serverinfo')
  expect((await defaultProfile.json()).result.calls.some((call: { service: string }) => call.service.startsWith('images'))).toBe(false)
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2/${path}`, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }
  const trial = await create('core/trials', { name: 'Plot image trial' })
  const study = await create('core/studies', { name: 'Plot image study', trial_id: trial })
  const otherStudy = await create('core/studies', { name: 'Another plot image study', trial_id: trial })
  const accession = await create('seed-bank/accessions', { number: 'PLOT-IMAGE-1' })
  const plot = await create('phenotyping/observation-units', { name: 'Photo Plot A', study_id: study, accession_id: accession })
  const wrongPlot = await create('phenotyping/observation-units', { name: 'Photo Plot B', study_id: otherStudy, accession_id: accession })
  const recordedEvent = await request.post(`/api/v2/phenotyping/studies/${study}/plot-events`, {
    headers,
    data: {
      request_id: randomUUID(), observation_unit_id: plot, name: eventName, event_type: 'soil_temperature',
      observed_time: observedTime, measurement_value: '18.40', measurement_unit: '°C',
    },
  })
  expect(recordedEvent.status()).toBe(200)
  const event = await recordedEvent.json()
  const plotEvent: PlotEventState = {
    recorder: writer, reviewer: reader, outsider, tenant, outsiderTenant: otherTenant,
    study, plot, event: event.id, actor: event.actor, recordedAt: event.recorded_at_ms,
  }
  const collection = imageCollection(study, plot)
  const query = { capture_source: imageSource }
  const png = await readFile(pngPath!)
  const postHeaders = { ...headers, 'Content-Type': 'image/png', 'Idempotency-Key': randomUUID() }
  expect((await request.post(imageCollection(study, wrongPlot), { params: query, headers: postHeaders, data: png })).status()).toBe(404)
  expect((await request.post(collection, { params: query, headers: { ...postHeaders, 'Content-Type': 'text/plain' }, data: png })).status()).toBe(415)
  expect((await request.post(collection, { params: query, headers: postHeaders, data: png.subarray(0, 40) })).status()).toBe(400)
  const extraBytes = await request.post(collection, { params: query, headers: postHeaders, data: Buffer.concat([png, Buffer.from('extra')]) })
  expect(extraBytes.status()).toBe(400)
  expect(await extraBytes.json()).toMatchObject({ message: 'Choose a valid still PNG of up to 2048 × 2048 pixels' })
  expect((await request.post(collection, { params: query, headers: postHeaders, data: Buffer.alloc(2 * 1024 * 1024 + 1) })).status()).toBe(413)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}'; SELECT count(*) FROM plot_image_uploads; ROLLBACK;`)).toBe('0')

  await signInThroughBrowser(page, writer, password!)
  await page.goto(`/studies/${study}?view=field&plot=${plot}`)
  const failed = await submitPlotImage(page, pngPath!)
  expect(failed.status()).toBe(503)
  const requestId = (await failed.request().allHeaders())['idempotency-key']
  expect(requestId).toMatch(/^[a-f0-9-]{36}$/)
  const panel = page.getByRole('region', { name: 'Plot Images' })
  await expect(panel.getByRole('alert')).toContainText('Image storage is unavailable')
  await expect(panel.getByText(requestId, { exact: true })).toBeVisible()
  await expect(panel.getByRole('button', { name: 'Download image' })).toHaveCount(0)
  const pendingKeys = await page.evaluate(() => Object.keys(sessionStorage).filter(key => key.startsWith('plot-image:')))
  expect(pendingKeys).toHaveLength(1)
  const [image, actor, sha256] = postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT id,actor_subject,sha256 FROM plot_image_uploads WHERE request_id='${requestId}'; ROLLBACK;`).split('|')
  expect(image).toMatch(/^[a-f0-9-]{36}$/)
  expect(sha256).toBe(createHash('sha256').update(png).digest('hex'))
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plot_image_uploads; SELECT count(*) FROM plot_image_completions; ROLLBACK;`)).toBe('1\n0')
  expect(await (await request.get(collection, { headers })).json()).toEqual([])
  expect((await request.get(`${collection}/${image}/content`, { headers })).status()).toBe(404)
  const state: PlotImageState = {
    writer, reader, outsider, tenant, study, plot, image, requestId, pendingKey: pendingKeys[0], actor, plotEvent,
  }
  await writeFile(statePath!, JSON.stringify(state), { mode: 0o600 })
  await panel.screenshot({ path: info.outputPath('plot-image-storage-failure.png'), animations: 'disabled' })
})

async function expectPrivatePlotImage(request: APIRequestContext, state: PlotImageState, password: string) {
  const headers = await signIn(request, state.reader, password)
  const collection = imageCollection(state.study, state.plot)
  const native = await request.get(collection, { headers })
  expect(native.status()).toBe(200)
  expect(await native.json()).toEqual([])
  expect(native.headers()['x-plot-image-metadata-read-id']).toBeUndefined()
  expect((await request.get(`${collection}/${state.image}/content`, { headers })).status()).toBe(404)
  const brapiList = await request.get('/brapi/v2/images', { headers })
  expect(brapiList.status()).toBe(200)
  expect((await brapiList.json()).result.data).toEqual([])
  expect((await request.get(`/brapi/v2/images/${state.image}`, { headers })).status()).toBe(404)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT id,request_id,actor_subject FROM plot_image_uploads;
    SELECT count(*) FROM plot_image_completions; SELECT count(*) FROM plot_image_content_reads;
    SELECT count(*) FROM plot_image_metadata_reads; ROLLBACK;`))
    .toBe(`${state.image}|${state.requestId}|${state.actor}\n0\n0\n0`)
}

test('preserves a private pending upload across restore', async ({ request }) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password,
    BREEDING_PLOT_IMAGE_PNG: pngPath } = process.env
  test.skip(!statePath || !password || !pngPath, 'Requires the isolated pending image restore.')
  expect(postgres('SELECT current_database()')).toBe('aum_breeding_isolation_image_pending')
  const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
  const headers = await signIn(request, state.writer, password!)
  const denied = await request.post(imageCollection(state.study, state.plot), {
    headers: { ...headers, 'Content-Type': 'image/png', 'Idempotency-Key': state.requestId },
    params: { capture_source: imageSource },
    data: await readFile(pngPath!),
  })
  expect(denied.status()).toBe(403)
  await expectPrivatePlotImage(request, state, password!)
})

for (const { reason, revoked } of [
  { reason: 'completion cannot be recorded', revoked: false },
  { reason: 'write access is revoked', revoked: true },
]) {
  test(`withholds a stored plot image when ${reason}`, async ({ page, request }, info) => {
    const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password,
      BREEDING_PLOT_IMAGE_PNG: pngPath } = process.env
    test.skip(!statePath || !password || !pngPath, 'Requires the isolated plot image upload harness.')
    const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
    await reopenPlotImageUpload(page, state, password!)
    const writeGrant = () => postgres(`SELECT count(*) FROM membership_permissions p
      JOIN memberships m ON m.id=p.membership_id JOIN users u ON u.id=m.user_id
      WHERE u.email='${state.writer}' AND p.permission='phenotyping:plot-image:write'`)
    expect(writeGrant()).toBe('1')
    if (revoked) {
      await expect.poll(() => postgres(`SELECT count(*) FROM pg_locks
        WHERE relation='plot_image_uploads'::regclass AND mode='ShareLock' AND granted`)).toBe('1')
    }
    const failed = await submitPlotImage(page, pngPath!)
    expect(writeGrant()).toBe(revoked ? '0' : '1')
    expect(failed.status()).toBe(revoked ? 403 : 503)
    expect((await failed.request().allHeaders())['idempotency-key']).toBe(state.requestId)
    await expectPrivatePlotImage(request, state, password!)
    expect(await page.evaluate(key => sessionStorage.getItem(key), state.pendingKey)).toBe(state.requestId)
    const panel = page.getByRole('region', { name: 'Plot Images' })
    await expect(panel.getByRole('alert')).toHaveText(revoked
      ? 'Upload permission could not be confirmed. Once access is restored, retry with the same file and capture source.'
      : 'The image bytes were saved. Retry with the same file and capture source to confirm the upload.')
    await expect(panel.getByRole('button', { name: 'Download image' })).toHaveCount(0)
    const screenshot = revoked ? 'plot-image-write-revoked.png' : 'plot-image-completion-failure.png'
    await panel.screenshot({ path: info.outputPath(screenshot), animations: 'disabled' })
  })
}

test('retries the reserved plot image and verifies authenticated download', async ({ page, request, browser, baseURL }, info) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password,
    BREEDING_PLOT_IMAGE_PNG: pngPath } = process.env
  test.skip(!statePath || !password || !pngPath, 'Requires the isolated plot image upload harness.')
  const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
  const png = await readFile(pngPath!)
  const headers = await signIn(request, state.writer, password!)
  const empty = await request.get('/brapi/v2/images', { headers })
  expect(empty.status()).toBe(200)
  expect((await empty.json()).result.data).toEqual([])
  expect(empty.headers()['x-plot-image-metadata-read-id']).toBeUndefined()
  expect((await request.get(`/brapi/v2/images/${state.image}`, { headers })).status()).toBe(404)
  const recovery = imageCollection(state.study, state.plot) + '/recover'
  const original = {
    params: { capture_source: imageSource },
    headers: { ...headers, 'Content-Type': 'image/png', 'Idempotency-Key': state.requestId }, data: png,
  }
  const unknown = await request.post(recovery, { ...original, headers: { ...original.headers, 'Idempotency-Key': randomUUID() } })
  expect(unknown.status()).toBe(404)
  const changed = await request.post(recovery, { ...original, params: { capture_source: 'Changed source' } })
  expect(changed.status()).toBe(404)
  expect(await changed.json()).toEqual(await unknown.json())
  const reader = await signIn(request, state.reader, password!)
  expect((await request.post(recovery, { ...original, headers: {
    ...reader, 'Content-Type': 'image/png', 'Idempotency-Key': state.requestId,
  } })).status()).toBe(403)
  await expectPrivatePlotImage(request, state, password!)

  // A fresh browser has no prior tab storage. The operator supplies only the original request ID.
  await signInThroughBrowser(page, state.writer, password!)
  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  const panel = page.getByRole('region', { name: 'Plot Images' })
  await panel.getByLabel('Recover an earlier upload').check()
  expect(await page.evaluate(key => sessionStorage.getItem(key), state.pendingKey)).toBeNull()
  await panel.getByLabel('Original upload request ID').fill(state.requestId)
  await panel.getByLabel('Capture source').fill(imageSource)
  await panel.getByLabel('PNG image').setInputFiles(pngPath!)
  const recover = async () => {
    const result = page.waitForResponse(response => response.request().method() === 'POST'
      && new URL(response.url()).pathname === recovery)
    await panel.getByRole('button', { name: 'Recover plot image' }).click()
    return result
  }
  // Commit through the real endpoint, then corrupt only the browser's receipt.
  await page.route(url => url.pathname === recovery, async route => {
    const response = await route.fetch()
    expect(response.status()).toBe(201)
    await route.fulfill({ response, json: { ...await response.json(), sha256: '0'.repeat(64) } })
  }, { times: 1 })
  const unconfirmed = await recover()
  expect((await unconfirmed.request().allHeaders())['idempotency-key']).toBe(state.requestId)
  await expect(panel.getByRole('alert')).toContainText('Could not verify the image receipt')
  await expect(panel.getByText('Plot image saved.', { exact: true })).toHaveCount(0)
  await expect(panel.getByText('No images recorded for this plot.')).toHaveCount(0)
  await expect(panel.getByLabel('Original upload request ID')).toHaveValue(state.requestId)
  await expect(panel.getByLabel('Capture source')).toHaveValue(imageSource)
  await panel.screenshot({ path: info.outputPath('plot-image-unconfirmed.png'), animations: 'disabled' })
  const saved = await recover()
  expect(saved.status()).toBe(201)
  expect((await saved.request().allHeaders())['idempotency-key']).toBe(state.requestId)
  await expect(page.getByText('Plot image saved.', { exact: true })).toBeVisible()
  expect(await page.evaluate(key => sessionStorage.getItem(key), state.pendingKey)).toBeNull()
  const collection = imageCollection(state.study, state.plot)
  const uploaded = await request.get(collection, { headers })
  expect(uploaded.status()).toBe(200)
  const [receipt] = await uploaded.json()
  expect(receipt.id).toBe(state.image)
  expect(receipt.uploaded_at_ms).toBeGreaterThan(0)
  state.uploadedAt = receipt.uploaded_at_ms
  const replayHeaders = { ...headers, 'Content-Type': 'image/png', 'Idempotency-Key': state.requestId }
  const retry = await request.post(collection, { params: { capture_source: imageSource }, headers: replayHeaders, data: png })
  expect(retry.status()).toBe(201)
  expect(await retry.json()).toEqual(receipt)
  expect((await request.post(collection, { params: { capture_source: 'Different source' }, headers: replayHeaders, data: png })).status()).toBe(409)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*) FROM plot_image_uploads; SELECT count(*) FROM plot_image_completions; ROLLBACK;`)).toBe('1\n1')
  state.brapiReadReceipts = await verifyBrApiPlotImages(request, state, password!, png.length)
  await writeFile(statePath!, JSON.stringify(state), { mode: 0o600 })
  const readerContext = await browser.newContext({ baseURL })
  try {
    await verifyPlotImageDownload(await readerContext.newPage(), request, info, state, password!, png)
  } finally {
    await readerContext.close()
  }
})

test('withholds plot image content before the archived object is restored', async ({ request }) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password } = process.env
  test.skip(!statePath || !password, 'Requires the isolated plot image upload harness.')
  const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
  const headers = await signIn(request, state.reader, password!)
  const collection = imageCollection(state.study, state.plot)
  const metadata = await request.get(collection, { headers })
  expect(metadata.status()).toBe(200)
  expect(await metadata.json()).toMatchObject([{ id: state.image, uploaded_at_ms: state.uploadedAt }])
  const unavailable = await request.get(`${collection}/${state.image}/content`, { headers })
  expect(unavailable.status()).toBe(503)
  expect(unavailable.headers()['x-plot-image-read-id']).toBeUndefined()
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*) FROM plot_image_content_reads WHERE image_id='${state.image}'; ROLLBACK;`)).toBe('1')
})

test('recovers the plot image from restored metadata and objects', async ({ page, request }, info) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password,
    BREEDING_PLOT_IMAGE_PNG: pngPath } = process.env
  test.skip(!statePath || !password || !pngPath, 'Requires the isolated plot image upload harness.')
  const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
  expect(postgres(`SELECT count(*) FROM pg_class WHERE relrowsecurity AND relforcerowsecurity AND oid IN
    ('plot_image_uploads'::regclass,'plot_image_completions'::regclass,'plot_image_content_reads'::regclass,'plot_image_metadata_reads'::regclass);
    SELECT count(*) FROM unnest(ARRAY['plot_image_uploads','plot_image_completions','plot_image_content_reads','plot_image_metadata_reads']) AS receipts(relation)
      WHERE has_table_privilege(relation,'SELECT') AND has_table_privilege(relation,'INSERT')
      AND NOT has_any_column_privilege(relation,'UPDATE') AND NOT has_table_privilege(relation,'DELETE,TRUNCATE');
    SELECT count(*) FROM plot_image_uploads;
    BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*) FROM plot_image_content_reads WHERE image_id='${state.image}'; ROLLBACK;`)).toBe('4\n4\n0\n1')
  expectPlotImageMetadataReceipt(state, state.brapiReadReceipts!.list, 'brapi_list')
  expectPlotImageMetadataReceipt(state, state.brapiReadReceipts!.detail, 'brapi_detail')
  const png = await readFile(pngPath!)
  await verifyBrApiPlotImages(request, state, password!, png.length)
  await verifyPlotImageDownload(page, request, info, state, password!, png)
  await verifyPersistedPlotEvent(request, state.plotEvent, password!)
  await expect(page.getByText('18.40 °C · soil_temperature', { exact: true })).toBeVisible()
  await verifyPlotImagePreview(page, info, state, png, 'plot-image-preview-after-restore.png')
  await verifyAlteredPlotImagePreview(page, state, png)
  await page.goto('/images')
  const row = page.getByRole('row').filter({ hasText: state.image })
  await expect(row).toContainText(state.plot)
  await expect(row).toContainText('image/png')
  await expect(page.getByRole('button', { name: /upload/i })).toHaveCount(0)
  await page.screenshot({ path: info.outputPath('brapi-image-catalogue-after-restore.png'), animations: 'disabled' })

  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  const preview = page.getByRole('button', { name: 'Preview image', exact: true })
  await expect(preview).toBeVisible()
  const headers = await signIn(request, state.reader, password!)
  postgres(`DELETE FROM membership_permissions p USING memberships m,users u
    WHERE p.membership_id=m.id AND m.user_id=u.id AND u.email='${state.reader}'
      AND p.permission='phenotyping:plot-image:read';`)
  const content = `${imageCollection(state.study, state.plot)}/${state.image}/content`
  const nextPreview = page.waitForResponse(response => new URL(response.url()).pathname === content)
  await preview.click()
  expect((await nextPreview).status()).toBe(403)
  const deniedPreview = page.getByRole('dialog', { name: 'Plot image preview' })
  await expect(deniedPreview.getByRole('alert')).toBeVisible()
  await expect(deniedPreview.getByRole('img')).toHaveCount(0)
  expect((await request.get(content, { headers })).status()).toBe(403)
  const previousMetadataReads = brapiImageMetadataReadCount(state.tenant)
  expect((await request.get('/brapi/v2/images', { headers })).status()).toBe(403)
  expect((await request.get(`/brapi/v2/images/${state.image}`, { headers })).status()).toBe(403)
  expect(brapiImageMetadataReadCount(state.tenant)).toBe(previousMetadataReads)
  expect(plotImageContentReadCount(state)).toBe(3)
})

test('revokes access during a plot image download', async ({ request }) => {
  const { BREEDING_PLOT_IMAGE_STATE: statePath, BREEDING_PLOT_IMAGE_PASSWORD: password } = process.env
  test.skip(!statePath || !password, 'Requires the isolated plot image restore and metadata lock.')
  const state: PlotImageState = JSON.parse(await readFile(statePath!, 'utf8'))
  expect(postgres('SELECT current_database()')).toBe('aum_breeding_isolation_plot_image_restore')
  const headers = await signIn(request, state.writer, password!)
  const canRead = () => postgres(`SELECT count(*) FROM membership_permissions p
    JOIN memberships m ON m.id=p.membership_id JOIN users u ON u.id=m.user_id
    WHERE u.email='${state.writer}' AND p.permission='phenotyping:plot-image:read'`)
  expect(canRead()).toBe('1')
  const before = plotImageContentReadCount(state)
  await expect.poll(() => postgres(`SELECT count(*) FROM pg_locks
    WHERE relation='plot_image_completions'::regclass AND mode='AccessExclusiveLock' AND granted`)).toBe('1')
  const path = `${imageCollection(state.study, state.plot)}/${state.image}/content`
  const response = await request.get(path, { headers })
  expect(canRead()).toBe('0')
  expect(response.status()).toBe(403)
  expect(response.headers()['x-plot-image-read-id']).toBeUndefined()
  expect((await response.body()).length).toBe(0)
  expect(plotImageContentReadCount(state)).toBe(before)
})

interface PlotEventState {
  recorder: string
  reviewer: string
  outsider: string
  tenant: string
  outsiderTenant: string
  study: string
  plot: string
  event: string
  actor: { email: string; issuer: string; subject: string }
  recordedAt: number
  firstReads?: { native: string; brapi: string }
}

const eventReadHeader = 'x-plot-event-read-id'

function expectEventRead(state: PlotEventState, id: string, source: string) {
  expect(id).toMatch(/^[a-f0-9-]{36}$/)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT r.source,r.actor_issuer,r.event_ids[1],cardinality(r.event_ids),r.recorded_at IS NOT NULL
      FROM plot_event_reads r JOIN users u ON u.id::text=r.actor_subject
      WHERE r.id='${id}' AND u.email='${state.reviewer}'; ROLLBACK;`))
    .toBe(`${source}|local|${state.event}|1|t`)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.outsiderTenant}';
    SELECT count(*) FROM plot_event_reads WHERE id='${id}'; ROLLBACK;`)).toBe('0')
}

async function verifyPersistedPlotEvent(request: APIRequestContext, state: PlotEventState, password: string) {
  const reviewer = await signIn(request, state.reviewer, password)
  const outsider = await signIn(request, state.outsider, password)
  const native = `/api/v2/phenotyping/studies/${state.study}/plot-events?observation_unit_id=${state.plot}`
  const response = await request.get(native, { headers: reviewer })
  expect(response.ok()).toBeTruthy()
  expect(await response.json()).toEqual([{
    id: state.event, study_id: state.study, observation_unit_id: state.plot, name: eventName,
    event_type: 'soil_temperature', measurement_value: '18.40', measurement_unit: '°C', observed_time: observedTime,
    actor: state.actor, recorded_at_ms: state.recordedAt,
  }])
  const nativeRead = response.headers()[eventReadHeader]
  expectEventRead(state, nativeRead, 'native_list')
  expect(response.headers()['cache-control']).toContain('no-store')
  const exchange = `/brapi/v2/events?eventDbId=${state.event}&studyDbId=${state.study}`
  const result = await request.get(exchange, { headers: reviewer })
  expect(result.ok()).toBeTruthy()
  expect((await result.json()).result.data).toMatchObject([{
    eventDbId: state.event, studyDbId: state.study, eventDateRange: { discreteDates: [observedTime] },
    eventParameters: [{ value: '18.40', units: '°C' }],
  }])
  const brapiRead = result.headers()[eventReadHeader]
  expectEventRead(state, brapiRead, 'brapi_list')
  expect(result.headers()['cache-control']).toContain('no-store')
  if (state.firstReads) {
    expectEventRead(state, state.firstReads.native, 'native_list')
    expectEventRead(state, state.firstReads.brapi, 'brapi_list')
    expect(new Set([nativeRead, brapiRead, state.firstReads.native, state.firstReads.brapi]).size).toBe(4)
  } else {
    state.firstReads = { native: nativeRead, brapi: brapiRead }
  }
  const count = (tenant: string) => postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plot_event_reads; ROLLBACK;`)
  const before = count(state.tenant)
  for (const path of [native, exchange]) {
    const head = await request.head(path, { headers: reviewer })
    expect(head.status()).toBe(200)
    expect(head.headers()[eventReadHeader]).toBeUndefined()
    const denied = await request.get(path, { headers: outsider })
    expect(denied.headers()[eventReadHeader]).toBeUndefined()
    if (path === native) expect(denied.status()).toBe(404)
    else expect((await denied.json()).result.data).toEqual([])
    const empty = await request.get(path + (path === native ? '&offset=1' : '&page=1'), { headers: reviewer })
    expect(empty.status()).toBe(200)
    expect(empty.headers()[eventReadHeader]).toBeUndefined()
    const body = await empty.json()
    expect(path === native ? body : body.result.data).toEqual([])
  }
  expect(count(state.tenant)).toBe(before)
  expect(count(state.outsiderTenant)).toBe('0')
  expect(postgres(`SELECT has_table_privilege('plot_event_reads','SELECT')
    AND has_table_privilege('plot_event_reads','INSERT')
    AND NOT has_any_column_privilege('plot_event_reads','UPDATE')
    AND NOT has_table_privilege('plot_event_reads','DELETE,TRUNCATE')
    AND relrowsecurity AND relforcerowsecurity FROM pg_class WHERE oid='plot_event_reads'::regclass;`)).toBe('t')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT count(*), bool_and(observed_at = '2026-11-26T08:15:00Z'::timestamptz),
      bool_and(actor->>'subject'='${state.actor.subject}'), bool_and(recorded_at IS NOT NULL)
    FROM events WHERE id='${state.event}' AND tenant_id='${state.tenant}'
      AND study_id='${state.study}' AND observation_unit_id='${state.plot}'; ROLLBACK;`)).toBe('1|t|t|t')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.outsiderTenant}';
    SELECT count(*) FROM events WHERE id='${state.event}'; ROLLBACK;`)).toBe('0')
  expect(postgres(`SELECT NOT has_table_privilege(current_user,'events','UPDATE')
    AND NOT has_table_privilege(current_user,'events','DELETE');`)).toBe('t')
}

async function verifyImageQuarantine(
  page: Page,
  request: APIRequestContext,
  info: TestInfo,
  accounts: string[],
  password: string,
) {
  const legacyId = '4f6a9eb6-a03c-4c84-9a91-34fd29132cf8'
  const message = 'Plot images are unavailable. Storage and retention policies are pending.'
  const native = '/api/v2/phenotyping/images'
  const brapi = '/brapi/v2/images'
  expect(accounts).toHaveLength(2)
  for (const email of accounts) {
    const headers = await signIn(request, email, password)
    const responses = [
      await request.get(native, { headers }),
      await request.get(`${native}/${legacyId}`, { headers }),
      await request.post(native, { headers, data: { name: 'Unavailable legacy write' } }),
    ]
    for (const response of responses) {
      expect(response.status()).toBe(501)
      expect(await response.json()).toEqual({ message })
    }
    const exchangeResponses = [
      await request.get(brapi, { headers }),
      await request.post(brapi, { headers, data: { imageName: 'Unavailable BrAPI write' } }),
      await request.post(`${brapi}/upload`, { headers }),
    ]
    for (const response of exchangeResponses) {
      expect(response.status()).toBe(501)
      expect(await response.json()).toEqual({ metadata: { status: [{ message, messageType: 'ERROR' }] } })
    }
    const serverInfo = await request.get('/brapi/v2/serverinfo', { headers })
    expect(serverInfo.ok()).toBeTruthy()
    const { calls } = (await serverInfo.json()).result
    expect(calls.some((call: { service: string }) => call.service.split('/').includes('images'))).toBe(false)
  }

  await signInThroughBrowser(page, accounts[0], password)
  const requests: string[] = []
  page.on('request', request => requests.push(new URL(request.url()).pathname))
  await page.goto('/images')
  await expect(page.getByRole('heading', { name: 'Images', exact: true })).toBeVisible()
  await expect(page.getByText('Plot image browsing is unavailable on this server.')).toBeVisible()
  expect(requests).toContain('/brapi/v2/serverinfo')
  expect(requests).not.toContain(brapi)
  await expect(page.getByRole('button', { name: /upload/i })).toHaveCount(0)
  await page.screenshot({ path: info.outputPath('plot-images-quarantine.png') })
}

test('reports that plot images are quarantined', async ({ page, request }, info) => {
  const stateFile = process.env.BREEDING_IMAGE_STATE
  const password = process.env.BREEDING_IMAGE_PASSWORD
  test.skip(!stateFile || !password, 'Run the isolated image quarantine harness.')
  if (!stateFile || !password) return

  const accounts: string[] = []
  for (const label of ['image-reviewer', 'image-other-organization']) {
    const email = `${label}-${randomUUID()}@example.test`
    const organization = randomUUID()
    expect((await request.post('/api/auth/register', { data: { email, password, name: label } })).ok()).toBeTruthy()
    postgres(`BEGIN;
      INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
      VALUES ('${organization}', '${label}', 'local', '${organization}', gen_random_uuid(), 'active');
      INSERT INTO memberships (id, user_id, organization_id, role, status)
      SELECT gen_random_uuid(), id, '${organization}', 'member', 'active' FROM users WHERE email='${email}';
      COMMIT;`)
    accounts.push(email)
  }
  await verifyImageQuarantine(page, request, info, accounts, password)
  await writeFile(stateFile, JSON.stringify(accounts), { mode: 0o600 })
})

test('preserves plot image quarantine after backup restore', async ({ page, request }, info) => {
  const stateFile = process.env.BREEDING_IMAGE_STATE
  const password = process.env.BREEDING_IMAGE_PASSWORD
  test.skip(!stateFile || !password, 'Run the isolated image quarantine harness.')
  if (!stateFile || !password) return

  const accounts = JSON.parse(await readFile(stateFile, 'utf8')) as string[]
  await verifyImageQuarantine(page, request, info, accounts, password)
})

test('records an attributed plot event from the study field tab', async ({ page, request }, info) => {
  const stateFile = process.env.BREEDING_EVENTS_STATE
  const password = process.env.BREEDING_EVENTS_PASSWORD
  test.skip(!stateFile || !password, 'Run the isolated plot event assurance harness.')
  const recorder = `event-recorder-${randomUUID()}@example.test`
  const reviewer = `event-reviewer-${randomUUID()}@example.test`
  const outsider = `event-outsider-${randomUUID()}@example.test`
  const organization = randomUUID()
  const outsiderOrganization = randomUUID()
  const tenant = randomUUID()
  const outsiderTenant = randomUUID()
  for (const email of [recorder, reviewer, outsider]) {
    expect((await request.post('/api/auth/register', { data: { email, password, name: 'Plot event fixture' } })).ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status) VALUES
      ('${organization}','Plot events','local','${organization}','${tenant}','active'),
      ('${outsiderOrganization}','Other plot events','local','${outsiderOrganization}','${outsiderTenant}','active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
      SELECT gen_random_uuid(), id, '${organization}', 'member', 'active'
      FROM users WHERE email IN ('${recorder}','${reviewer}');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
      SELECT gen_random_uuid(), id, '${outsiderOrganization}', 'member', 'active' FROM users WHERE email='${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
      SELECT id, permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read'), ('germplasm:accession:write')) grants(permission)
      WHERE organization_id='${organization}';
    INSERT INTO membership_permissions (membership_id, permission)
      SELECT id, 'germplasm:accession:read' FROM memberships WHERE organization_id='${outsiderOrganization}'; COMMIT;`)
  const headers = await signIn(request, recorder, password!)
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2/${path}`, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }
  const trial = await create('core/trials', { name: 'Plot event trial' })
  const study = await create('core/studies', { name: 'Plot event study', trial_id: trial })
  const accession = await create('seed-bank/accessions', { number: 'PLOT-EVENT-1' })
  const plot = await create('phenotyping/observation-units', { name: 'Plot A', study_id: study, accession_id: accession })
  await signInThroughBrowser(page, recorder, password!)
  await page.goto(`/studies/${study}?view=field&plot=${plot}`)
  await expect(page.getByText('Selected plot Plot A', { exact: true })).toBeVisible()
  const fillEvent = async () => {
    await page.getByLabel('Event name').fill(eventName)
    await page.getByLabel('Event type').fill('soil_temperature')
    await page.getByLabel('Observed time with UTC offset').fill(observedTime)
    await page.getByLabel('Measurement value').fill('18.40')
    await page.getByLabel('Measurement unit').fill('°C')
  }
  await fillEvent()
  let lostRequestId = ''
  let originalEvent: unknown
  await page.route('**/plot-events', async route => {
    expect(route.request().method()).toBe('POST')
    lostRequestId = route.request().postDataJSON().request_id
    const response = await route.fetch()
    expect(response.ok()).toBeTruthy()
    originalEvent = await response.json()
    await route.abort('failed')
  }, { times: 1 })
  await page.getByRole('button', { name: 'Record plot event' }).click()
  const eventPanel = page.getByLabel('Plot Events', { exact: true })
  await expect(eventPanel.getByRole('alert')).toBeVisible()
  expect(lostRequestId).toMatch(/^[\da-f-]{36}$/)
  expect(originalEvent).toEqual(expect.objectContaining({ name: eventName }))

  await page.reload()
  await fillEvent()
  const saved = page.waitForResponse(response => response.request().method() === 'POST' && response.url().endsWith('/plot-events'))
  await page.getByRole('button', { name: 'Record plot event' }).click()
  const response = await saved
  expect(response.ok()).toBeTruthy()
  expect(response.request().postDataJSON().request_id).toBe(lostRequestId)
  const result = await response.json()
  expect(result).toEqual(originalEvent)
  expect(result.actor.email).toBe(recorder)
  expect(result.recorded_at_ms).toBeGreaterThan(0)
  await expect(page.getByText('Plot event saved.')).toBeVisible()
  expect(await page.evaluate(() => Object.keys(sessionStorage).filter(key => key.startsWith('plot-event:')))).toEqual([])
  await expect(page.getByText('18.40 °C · soil_temperature')).toBeVisible()
  const state: PlotEventState = {
    recorder, reviewer, outsider, tenant, outsiderTenant, study, plot,
    event: result.id, actor: result.actor, recordedAt: result.recorded_at_ms,
  }
  await verifyPersistedPlotEvent(request, state, password!)
  await writeFile(stateFile!, JSON.stringify(state), { mode: 0o600 })
  await page.getByText('18.40 °C · soil_temperature').scrollIntoViewIfNeeded()
  await page.screenshot({ path: info.outputPath('plot-event-saved.png'), animations: 'disabled' })
})

test('reads the plot event after PostgreSQL and API restart', async ({ page, request }, info) => {
  const stateFile = process.env.BREEDING_EVENTS_STATE
  const password = process.env.BREEDING_EVENTS_PASSWORD
  test.skip(!stateFile || !password, 'Run the isolated plot event assurance harness.')
  const state = JSON.parse(await readFile(stateFile!, 'utf8')) as PlotEventState
  await verifyPersistedPlotEvent(request, state, password!)
  await signInThroughBrowser(page, state.reviewer, password!)
  await page.goto(`/studies/${state.study}?view=field&plot=${state.plot}`)
  const event = page.getByRole('listitem').filter({ hasText: eventName })
  await expect(event).toContainText('18.40 °C · soil_temperature')
  await expect(event).toContainText(observedTime)
  await expect(event).toContainText(state.recorder)
  await expect(event.locator('time').last()).toHaveAttribute('datetime', new Date(state.recordedAt).toISOString())
  const receipt = page.getByLabel('Plot event read receipt')
  await expect(receipt).toBeVisible()
  expectEventRead(state, await receipt.innerText(), 'native_list')
  await event.scrollIntoViewIfNeeded()
  await page.screenshot({ path: info.outputPath('plot-event-review-after-restart.png'), animations: 'disabled' })

  const headers = await signIn(request, state.recorder, password!)
  const path = `/api/v2/phenotyping/studies/${state.study}/plot-events`
  const second = await request.post(path, { headers, data: {
    observation_unit_id: state.plot, request_id: randomUUID(), name: eventName,
    event_type: 'soil_temperature', observed_time: '2026-11-27T09:15:00+01:00',
    measurement_value: '19.20', measurement_unit: '°C',
  } })
  expect(second.ok()).toBeTruthy()
  const newer = (await second.json()).id
  expect(newer).toMatch(/^[a-f0-9-]{36}$/)
  const reviewer = await signIn(request, state.reviewer, password!)
  for (const [url, source] of [
    [path, 'native_list'], [`/brapi/v2/events?studyDbId=${state.study}`, 'brapi_list'],
  ]) {
    const response = await request.get(url, { headers: reviewer })
    expect(response.ok()).toBeTruthy()
    const body = await response.json()
    const ids = source === 'native_list'
      ? body.map((row: { id: string }) => row.id)
      : body.result.data.map((row: { eventDbId: string }) => row.eventDbId)
    expect(ids).toEqual([newer, state.event])
    const id = response.headers()[eventReadHeader]
    expect(id).toMatch(/^[a-f0-9-]{36}$/)
    expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
      SELECT source, array_to_string(event_ids, ',') FROM plot_event_reads WHERE id='${id}'; ROLLBACK;`))
      .toBe(`${source}|${ids.join(',')}`)
  }
  const last = await request.get(path + '?limit=1&offset=1', { headers: reviewer })
  expect(last.headers()['x-plot-event-total']).toBe('2')
  expectEventRead(state, last.headers()[eventReadHeader], 'native_list')
})

test('withholds measured events when read receipts cannot be recorded', async ({ request }) => {
  const stateFile = process.env.BREEDING_EVENTS_STATE
  const password = process.env.BREEDING_EVENTS_PASSWORD
  test.skip(!stateFile || !password, 'Run the isolated plot event assurance harness.')
  const state = JSON.parse(await readFile(stateFile!, 'utf8')) as PlotEventState
  const headers = await signIn(request, state.reviewer, password!)
  for (const path of [
    `/api/v2/phenotyping/studies/${state.study}/plot-events`, `/brapi/v2/events?studyDbId=${state.study}`,
  ]) {
    const response = await request.get(path, { headers })
    expect(response.status()).toBe(500)
    expect(response.headers()[eventReadHeader]).toBeUndefined()
    expect(await response.json()).toEqual({ error: { message: 'Plot event operation failed' } })
  }
})

type ExchangeObservation = {
  observationDbId: string
  observationUnitDbId: string
  observationVariableDbId: string
  value: string
  unit: string
}

type ExtendedPilotImage = {
  id: string
  uploadedAt: number
  firstRead?: { id: string; recordedAt: string }
}

type ExchangeState = {
  tenant: string
  reviewer: string
  recorder: string
  study: string
  plots: string[]
  firstMeasurementRead: string
  firstBrapiRead?: string
  batch: string
  batchCreatedAtMs: number
  observations: ExchangeObservation[]
  linkedPilot?: LinkedPilotState
  extendedPilot?: ExtendedPilotState & { plotImage: ExtendedPilotImage }
  firstStudyExport?: string
  baselineExport?: { id: string; hash: string }
}

const observationExchangePath = '/brapi/v2/observations'
const nativeObservations = '/api/v2/phenotyping/observations'
const exchangeCorrectionReason = 'Verified the ruler reading against the field notes'

function grantStudyEditor(email: string, tenant: string, study: string) {
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'phenotyping:study:' || s.id::text || ':correct'
    FROM memberships m JOIN users u ON u.id=m.user_id JOIN organizations o ON o.id=m.organization_id
    JOIN studies s ON s.tenant_id=o.tenant_id
    WHERE o.tenant_id='${tenant}' AND s.id='${study}' AND s.trial_id IS NOT NULL
      AND u.email='${email}' AND u.is_active AND m.status='active' AND o.status='active'
    RETURNING membership_id; COMMIT;`)).toMatch(/^[0-9a-f-]{36}$/)
}

async function openAuditedPlot(page: Page, study: string, plot: string) {
  const read = page.waitForResponse(response => {
    const url = new URL(response.url())
    return url.pathname === nativeObservations && url.searchParams.get('observation_unit_id') === plot
  })
  await page.goto(`/studies/${study}?view=field&plot=${plot}`)
  const headers = (await read).headers()
  expect(headers['cache-control']).toBe('no-store')
  const receipt = headers['x-fieldbook-read-id']
  expect(receipt).toMatch(/^[0-9a-f-]{36}$/)
  return receipt
}

function measurementRead(state: ExchangeState, receipt: string) {
  return JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${state.tenant}';
    SELECT json_build_object('actor_matches', r.actor_subject=u.id::text,
        'recorded', r.recorded_at IS NOT NULL, 'issuer_present', r.actor_issuer <> '',
        'plot', r.plot_id, 'study', r.study_id, 'source', r.source, 'revisions', r.revisions)
    FROM field_measurement_reads r JOIN users u ON u.email='${state.reviewer}' WHERE r.id='${receipt}';
    ROLLBACK;`))
}

async function reconcileExtendedPlotImage(page: Page, request: APIRequestContext, info: TestInfo,
  state: ExchangeState, headers: Headers, denied: Headers, linked: LinkedPilotState,
  extended: NonNullable<ExchangeState['extendedPilot']>) {
  const { tenant, study, reviewer, recorder } = state
  const { plot, sample } = linked.wells[0]
  const saved = extended.plotImage
  const reader = { tenant, study, plot, image: saved.id, reader: reviewer }
  const png = await readFile(process.env.BREEDING_PLOT_IMAGE_PNG!)
  const digest = createHash('sha256').update(png).digest('hex')
  const collection = imageCollection(study, plot)
  const metadata = await request.get(collection, { headers })
  expect(metadata.status()).toBe(200)
  expect(await metadata.json()).toMatchObject([{
    id: saved.id, study_id: study, observation_unit_id: plot, capture_source: imageSource,
    sha256: digest, byte_length: png.length, uploaded_at_ms: saved.uploadedAt,
  }])
  const brapiImage = `/brapi/v2/images/${saved.id}`
  const detail = await request.get(brapiImage, { headers })
  expect(detail.status()).toBe(200)
  expect(await detail.json()).toMatchObject({ result: {
    imageDbId: saved.id, observationUnitDbId: plot, imageFileSize: png.length, mimeType: 'image/png',
  } })
  for (const path of [collection, `${collection}/${saved.id}/content`, brapiImage]) {
    expect((await request.get(path, { headers: denied })).status(), path).toBe(404)
  }
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT o.accession_id, s.id, e.id, i.sha256, i.actor_issuer, i.actor_subject=u.id::text
      FROM plot_image_uploads i JOIN plot_image_completions c ON (c.tenant_id,c.image_id)=(i.tenant_id,i.id)
      JOIN observation_units o ON (o.tenant_id,o.assigned_study_id,o.id)=(i.tenant_id,i.study_id,i.observation_unit_id)
      JOIN events e ON (e.tenant_id,e.study_id,e.observation_unit_id)=(o.tenant_id,o.assigned_study_id,o.id)
      JOIN samples s ON (s.tenant_id,s.observation_unit_id,s.germplasm_id)=(o.tenant_id,o.id,o.accession_id)
      JOIN users u ON u.email='${recorder}'
      WHERE i.id='${saved.id}' AND e.id='${extended.event}' AND s.id='${sample}'; ROLLBACK;`))
    .toBe(`${linked.accession}|${sample}|${extended.event}|${digest}|local|t`)
  await expect(page.getByRole('button', { name: 'Upload plot image' })).toHaveCount(0)
  const read = await verifyPlotImagePreview(page, info, reader, png, 'extended-plot-image-preview.png')
  if (saved.firstRead) {
    expect(read.id).not.toBe(saved.firstRead.id)
    expect(plotImageReadTime(reader, saved.firstRead.id)).toBe(saved.firstRead.recordedAt)
  } else {
    saved.firstRead = read
  }
}

async function reconcileExchange(page: Page, request: APIRequestContext, password: string, state: ExchangeState, info: TestInfo) {
  const headers = await signIn(request, state.reviewer, password)
  const { observations, study, batch, tenant, reviewer, recorder } = state
  const corrected = observations[0]
  const source = await request.get(`${nativeObservations}/${corrected.observationDbId}/creation`, { headers })
  expect(source.status()).toBe(200)
  expect(await source.json()).toMatchObject({ actor: { email: recorder, issuer: 'local' },
    recorded_at_ms: state.batchCreatedAtMs, batch: { id: batch, source: 'brapi' } })
  const expected = observations.map((observation, index) => ({
    ...observation, ...(index === 0 ? { value: '75.5' } : {}),
  }))
  const listing = await request.get(observationExchangePath, { headers, params: { studyDbId: study } })
  expect(listing.status()).toBe(200)
  const brapiReadId = listing.headers()['x-fieldbook-read-id']
  expect(brapiReadId).toMatch(/^[0-9a-f-]{36}$/)
  expect(listing.headers()['cache-control']).toBe('no-store')
  const { result: { data } } = await listing.json()
  expect(data).toEqual(expect.arrayContaining(expected))
  expect(data).toHaveLength(4)
  const brapiRead = {
    actor_matches: true, recorded: true, issuer_present: true, source: 'brapi_list', plot: null, study,
    revisions: [...observations].sort((a, b) => a.observationDbId.localeCompare(b.observationDbId)).map(item => ({
      measurement_id: item.observationDbId, revision: item === corrected ? 1 : 0,
      study_id: study, plot_id: item.observationUnitDbId,
    })),
  }
  expect(measurementRead(state, brapiReadId)).toEqual(brapiRead)
  if (state.firstBrapiRead) {
    expect(measurementRead(state, state.firstBrapiRead)).toEqual(brapiRead)
  } else {
    state.firstBrapiRead = brapiReadId
  }
  const plotRevisions = observations.filter(item => item.observationUnitDbId === state.plots[0])
  const firstRead = measurementRead(state, state.firstMeasurementRead)
  expect(firstRead).toMatchObject({ actor_matches: true, recorded: true, issuer_present: true, study, plot: state.plots[0] })
  expect(firstRead.revisions).toHaveLength(plotRevisions.length)
  expect(firstRead.revisions).toEqual(expect.arrayContaining(plotRevisions.map(item => ({
    measurement_id: item.observationDbId, revision: 0,
  }))))
  const nativePage = await request.get(nativeObservations, {
    headers, params: { observation_unit_id: state.plots[0], limit: 1, offset: 0 },
  })
  expect(nativePage.ok(), `Native plot read returned ${nativePage.status()} ${await nativePage.text()}`).toBeTruthy()
  const [item] = await nativePage.json()
  expect(item.id).toBe(corrected.observationDbId)
  expect(item.revision).toBe(1)
  expect(measurementRead(state, nativePage.headers()['x-fieldbook-read-id']).revisions)
    .toEqual([{ measurement_id: item.id, revision: 1 }])
  const emptyPage = await request.get(nativeObservations, {
    headers, params: { observation_unit_id: state.plots[0], limit: 1, offset: 100 },
  })
  expect(await emptyPage.json()).toEqual([])
  expect(emptyPage.headers()['x-fieldbook-read-id']).toBeUndefined()
  const head = await request.head(nativeObservations, { headers, params: { observation_unit_id: state.plots[0] } })
  expect(head.ok()).toBeTruthy()
  expect(head.headers()['x-fieldbook-read-id']).toBeUndefined()
  expect(postgres(`SELECT has_table_privilege('field_measurement_reads', 'SELECT')
    AND has_table_privilege('field_measurement_reads', 'INSERT')
    AND NOT has_any_column_privilege('field_measurement_reads', 'UPDATE')
    AND NOT has_table_privilege('field_measurement_reads', 'DELETE,TRUNCATE');
    SELECT count(*) FROM field_measurement_reads;`)).toBe('t\n0')
  const detail = await request.get(`${observationExchangePath}/${corrected.observationDbId}`, { headers })
  expect(detail.status()).toBe(200)
  expect((await detail.json()).result).toEqual(expected[0])
  const detailReadId = detail.headers()['x-fieldbook-read-id']
  expect(detailReadId).toMatch(/^[0-9a-f-]{36}$/)
  expect(measurementRead(state, detailReadId)).toMatchObject({
    actor_matches: true, source: 'brapi_detail', plot: state.plots[0], study,
    revisions: [{ measurement_id: corrected.observationDbId, revision: 1, study_id: study, plot_id: state.plots[0] }],
  })
  const brapiHead = await request.head(observationExchangePath, { headers, params: { studyDbId: study } })
  expect(brapiHead.ok()).toBeTruthy()
  expect(brapiHead.headers()['x-fieldbook-read-id']).toBeUndefined()
  const brapiEmpty = await request.get(observationExchangePath, { headers, params: { studyDbId: study, page: 1 } })
  expect((await brapiEmpty.json()).result.data).toEqual([])
  expect(brapiEmpty.headers()['x-fieldbook-read-id']).toBeUndefined()
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM observations;
    SELECT b.source, b.actor->>'email', cardinality(b.observation_ids), b.recorded_at IS NOT NULL
    FROM field_measurement_batches b WHERE b.id='${batch}';
    SELECT revision, actor->>'email', reason, before_snapshot->>'value', after_snapshot->>'value', changed_at IS NOT NULL
    FROM field_measurement_corrections WHERE observation_id='${corrected.observationDbId}';
    ROLLBACK;`)).toBe(`4\nbrapi|${recorder}|4|t\n1|${reviewer}|${exchangeCorrectionReason}|75|75.5|t`)

  const exportPath = `/api/v2/phenotyping/studies/${study}/measurements.csv`
  const exportedFromApi = await request.get(exportPath, { headers })
  expect(exportedFromApi.status(), 'Study CSV should be available from the authoritative API').toBe(200)
  expect(exportedFromApi.headers()['cache-control']).toBe('no-store')
  const download = page.waitForEvent('download')
  const browserExport = page.waitForResponse(response => new URL(response.url()).pathname === exportPath)
  await page.getByRole('button', { name: 'Export Study CSV' }).click()
  const downloaded = await download
  const exportId = (await browserExport).headers()['x-study-export-id']
  expect(exportId).toMatch(/^[0-9a-f-]{36}$/)
  const csv = await readFile(await downloaded.path(), 'utf8')
  expect(csv).toBe(await exportedFromApi.text())
  const fingerprint = createHash('sha256').update(csv).digest('hex')
  if (state.baselineExport) {
    const original = state.baselineExport
    const response = await request.get(`/api/v2/phenotyping/studies/${study}/measurement-exports/${original.id}`, { headers })
    expect(await response.json()).toMatchObject({
      csv_sha256: original.hash, measurement_count: 4, changed: 1, missing: 0, added: 0,
    })
    const panel = page.getByRole('region', { name: 'Verify study CSV' })
    const id = panel.getByLabel('Export receipt ID')
    await expect(id).toHaveValue(exportId)
    await panel.getByLabel('Study CSV file').setInputFiles({
      name: 'study.csv', mimeType: 'text/csv', buffer: Buffer.from(csv),
    })
    await panel.getByRole('button', { name: 'Verify CSV' }).click()
    await expect(panel).toContainText('File matches this export')
    await expect(panel).toContainText('Measurement revisions match')
    await expect(panel).toContainText(fingerprint)
    await id.fill(original.id)
    await expect(panel).not.toContainText('File matches this export')
    await panel.getByRole('button', { name: 'Verify CSV' }).click()
    await expect(panel).toContainText('File differs from this export')
    await expect(panel).toContainText('1 changed')
    await panel.screenshot({ path: info.outputPath('study-csv-verification.png') })
  }
  const receipt = JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT json_build_object('actor', e.actor->>'email', 'attributed', e.actor->>'subject'=u.id::text,
        'recorded', e.recorded_at IS NOT NULL, 'hash', e.csv_sha256, 'rows', e.rows)
      FROM field_measurement_exports e JOIN users u ON u.email='${reviewer}'
      WHERE e.study_id='${study}' AND e.id='${exportId}';
    ROLLBACK;`))
  expect(receipt).toMatchObject({ actor: reviewer, attributed: true, recorded: true, hash: fingerprint })
  expect(receipt.rows).toHaveLength(4)
  expect(receipt.rows).toEqual(expect.arrayContaining(observations.map((entry, index) => expect.objectContaining({
    measurement_id: entry.observationDbId, plot_id: entry.observationUnitDbId, revision: index === 0 ? 1 : 0,
  }))))
  if (state.firstStudyExport) {
    expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT csv_sha256 FROM field_measurement_exports WHERE study_id='${study}' AND id='${state.firstStudyExport}';
      ROLLBACK;`)).toBe(fingerprint)
  } else {
    state.firstStudyExport = exportId
  }
  expect(postgres(`SELECT has_table_privilege('field_measurement_exports', 'SELECT')
    AND has_table_privilege('field_measurement_exports', 'INSERT')
    AND NOT has_any_column_privilege('field_measurement_exports', 'UPDATE')
    AND NOT has_table_privilege('field_measurement_exports', 'DELETE,TRUNCATE');`)).toBe('t')
  const exported: string[][] = JSON.parse(execFileSync('python3', ['-c', `
import csv, json, sys
fields = ('measurement_id', 'plot_id', 'value', 'unit', 'study_id', 'accession_id', 'accession_number')
print(json.dumps([tuple(row[key] for key in fields) for row in csv.DictReader(sys.stdin)]))
`], { input: csv, encoding: 'utf8' }))
  expect(exported).toHaveLength(4)
  expect(exported.map(row => row.slice(0, 4))).toEqual(expect.arrayContaining(expected.map(row => [
    row.observationDbId, row.observationUnitDbId, row.value, row.unit,
  ])))
  const linked = state.linkedPilot
  if (!linked) return
  await downloaded.saveAs(info.outputPath('linked-study-measurements.csv'))
  expect(exported.map(row => row.slice(4))).toEqual(expected.map(() => [study, linked.accession, pilotAccessionNumber]))

  const denied = await signIn(request, linked.outsider, password)
  const deniedRead = await request.get(nativeObservations, { headers: denied, params: { observation_unit_id: state.plots[0] } })
  expect(await deniedRead.json()).toEqual([])
  expect(deniedRead.headers()['x-fieldbook-read-id']).toBeUndefined()
  expect((await request.get(exportPath, { headers: denied })).status()).toBe(404)
  expect(postgres('SELECT count(*) FROM field_measurement_exports;')).toBe('0')
  expect((await request.get(`${observationExchangePath}/${corrected.observationDbId}`, { headers: denied })).status()).toBe(404)
  await reconcileLinkedPilotRecords(request, page, headers, denied, linked, study, corrected.observationVariableDbId, info)
  const extended = state.extendedPilot
  if (extended) {
    const writer = await signIn(request, recorder, password)
    await verifyExtendedPilotRecords(request, page, info, headers, denied, writer, linked, study, extended)
    expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*), count(DISTINCT m.id), bool_and(m.actor_subject=u.id::text AND m.actor_issuer='local'),
        sum(CASE WHEN m.kind='transfer' THEN 0 WHEN m.from_vault_id IS NULL THEN m.quantity_scaled
                 ELSE -m.quantity_scaled END)
      FROM seedbank_lot_movements m JOIN users u ON u.email='${recorder}'
      JOIN seed_lots l ON (l.tenant_id,l.id)=(m.tenant_id,m.lot_id)
      WHERE l.id='${extended.lot}' AND l.accession_id='${linked.accession}';
      ROLLBACK;`)).toBe('6|6|t|91')
    await reconcileExtendedPlotImage(page, request, info, state, headers, denied, linked, extended)
    expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*), count(DISTINCT c.sample_id) FROM genotype_datasets d JOIN call_sets c
        ON c.tenant_id=d.tenant_id AND c.variant_set_id=d.variant_set_id WHERE d.variant_set_id='${extended.dataset}';
      SELECT count(*) FROM calls WHERE dataset_id='${extended.dataset}';
      SELECT count(*) FROM plate_submission_manifests WHERE plate_id='${linked.plate}' AND id='${extended.manifest.id}';
      SELECT count(*) FROM plate_return_receipts WHERE plate_id='${linked.plate}'
        AND manifest_id='${extended.manifest.id}' AND source_sha256='${extended.savedReturn.source_sha256}';
      SELECT e.plate_id, e.manifest_id, e.sha256, e.actor_issuer, e.actor_subject=u.id::text, e.recorded_at IS NOT NULL
        FROM plate_manifest_exports e CROSS JOIN users u WHERE e.id='${extended.firstManifestExport}' AND u.email='${reviewer}';
      SELECT count(*) FROM cross_executions WHERE offspring_id='${extended.offspring}';
      ROLLBACK;`)).toBe(`2|2\n7\n1\n1\n${linked.plate}|${extended.manifest.id}|${extended.manifest.sha256}|local|t|t\n1`)
  }
  expect(postgres(`SELECT current_user='aum_runtime' AND NOT rolsuper AND NOT rolbypassrls
    FROM pg_roles WHERE rolname=current_user;
    BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT i.mode, i.record_count, i.actor_subject=u.id::text, i.recorded_at IS NOT NULL
      FROM accession_passports p JOIN accession_passport_imports i ON i.tenant_id=p.tenant_id AND i.id=p.batch_id
      JOIN users u ON u.email='${recorder}' WHERE p.accession_id='${linked.accession}' AND i.id='${linked.passportReceipt}';
    SELECT count(*) FROM samples s JOIN observation_units o ON o.tenant_id=s.tenant_id AND o.id=s.observation_unit_id
      JOIN plate_well_assignments w ON w.tenant_id=s.tenant_id AND w.sample_id=s.id
      WHERE o.study_id='${study}' AND o.accession_id='${linked.accession}' AND s.germplasm_id=o.accession_id AND w.plate_id='${linked.plate}';
    SELECT actor->>'email', jsonb_array_length(rows), recorded_at IS NOT NULL FROM plate_map_events
      WHERE plate_id='${linked.plate}' AND id='${linked.mapReceipt}' AND action='import';
    SELECT actor->>'email', jsonb_array_length(rows), recorded_at IS NOT NULL FROM plate_map_events
      WHERE plate_id='${linked.plate}' AND action='export' ORDER BY recorded_at DESC LIMIT 1;
    SELECT count(*) FROM plate_map_events WHERE id='${linked.rejectedMapRequest}';
    ROLLBACK;`)).toBe(`t\nenrich|1|t|t\n2\n${recorder}|2|t\n${reviewer}|2|t\n0`)
}

test('exchanges a BrAPI fieldbook batch with the native fieldbook', async ({ page, request, browser, baseURL }, info) => {
  const pilot = process.env.BREEDING_LINKED_PILOT === '1'
  const extendedPilot = process.env.BREEDING_EXTENDED_PILOT === '1'
  const password = process.env.BREEDING_EXCHANGE_PASSWORD ?? randomUUID()
  const tenant = randomUUID()
  const organization = randomUUID()
  const email = `exchange-${randomUUID()}@example.test`
  const reviewer = `reviewer-${email}`
  const outsider = `outsider-${email}`
  const visitor = `visitor-${email}`
  const foreignOrganization = randomUUID()
  const foreignTenant = randomUUID()
  for (const account of [email, reviewer, outsider, visitor]) {
    expect((await request.post('/api/auth/register', {
      data: { email: account, password, name: 'Fieldbook exchange fixture' },
    })).ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${organization}', 'Fieldbook exchange', 'local', '${organization}', '${tenant}', 'active'),
           ('${foreignOrganization}', 'Fieldbook exchange outsider', 'local', '${foreignOrganization}', '${foreignTenant}', 'active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${organization}', 'member', 'active' FROM users WHERE email IN ('${email}', '${reviewer}');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${foreignOrganization}', 'member', 'active' FROM users WHERE email='${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, permission FROM memberships
    CROSS JOIN (VALUES ('germplasm:accession:read'), ('germplasm:accession:write')${pilot ? ", ('genotyping.read'), ('genotyping.write')" : ''}) grants(permission)
    WHERE organization_id='${organization}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read')${pilot ? ", ('genotyping.read'), ('genotyping.write')" : ''}) grants(permission)
    WHERE organization_id='${foreignOrganization}';
    COMMIT;`)
  if (extendedPilot) {
    postgres(`BEGIN;
      INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, grant_name FROM memberships m JOIN users u ON u.id=m.user_id
        CROSS JOIN (VALUES ('phenotyping:plot-image:read'), ('seedbank:movement:read')) grants(grant_name)
        WHERE u.email IN ('${email}','${reviewer}','${outsider}')
        UNION ALL
        SELECT m.id, grant_name FROM memberships m JOIN users u ON u.id=m.user_id
        CROSS JOIN (VALUES ('phenotyping:plot-image:write'), ('seedbank:movement:write')) grants(grant_name)
        WHERE u.email='${email}'; COMMIT;`)
  }
  const headers = await signIn(request, email, password)
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2${path}`, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }

  const trial = await create('/core/trials', { name: 'Fieldbook exchange trial' })
  const study = await create('/core/studies', { name: 'Fieldbook exchange study', code: 'EXCHANGE', trial_id: trial })
  grantStudyEditor(reviewer, tenant, study)
  if (pilot) grantStudyEditor(email, tenant, study)
  const accession = await create('/seed-bank/accessions', { number: pilotAccessionNumber })
  const otherStudy = await create('/core/studies', { name: 'Other fieldbook study', code: 'OTHER', trial_id: trial })
  const emptyExportPath = `/api/v2/phenotyping/studies/${otherStudy}/measurements.csv`
  const emptyExport = await request.get(emptyExportPath, { headers })
  expect(emptyExport.status()).toBe(200)
  expect(await emptyExport.text()).toBe('')
  expect(emptyExport.headers()['x-study-export-id']).toBeUndefined()
  expect((await request.head(emptyExportPath, { headers })).status()).toBe(405)
  const otherPlot = await create('/phenotyping/observation-units', { name: 'Other plot', study_id: otherStudy, accession_id: accession })
  const plots = []
  for (const name of ['Plot A', 'Plot B']) {
    plots.push(await create('/phenotyping/observation-units', { name, study_id: study, accession_id: accession }))
  }
  const variables: { id: string; unit: string }[] = []
  for (const fixture of [
    { name: 'Plant height', unit: 'cm', method: 'Vertical ruler measurement' },
    { name: 'Tiller count', unit: 'tillers', method: 'Direct count' },
  ]) {
    const trait = await create('/phenotyping/traits', { name: fixture.name })
    const method = await create('/phenotyping/methods', { name: fixture.method })
    const scale = await create('/phenotyping/scales', { name: fixture.unit, data_type: 'Numerical', unit: fixture.unit })
    const variable = await create('/phenotyping/standard-variables', {
      name: fixture.name, trait_id: trait, method_id: method, scale_id: scale,
    })
    const field = await create('/phenotyping/field-traits', { name: fixture.name, unit: fixture.unit })
    expect((await request.post(`/api/v2/phenotyping/field-traits/${field}/variable`, {
      headers, data: { variable_id: variable },
    })).ok()).toBeTruthy()
    variables.push({ id: variable, unit: fixture.unit })
  }

  const path = observationExchangePath
  const rows = plots.flatMap((plot, index) => variables.map((variable, column) => ({
    studyDbId: study,
    observationUnitDbId: plot,
    observationVariableDbId: variable.id,
    value: column === 0 ? String(75 + index) : String(3 + index),
  })))
  const denied = await signIn(request, outsider, password)
  expect(await (await request.get('/api/auth/me', { headers: denied })).json()).toMatchObject({ tenant_id: foreignTenant })
  const noOrganization = await signIn(request, visitor, password)
  postgres(`BEGIN; SET LOCAL app.current_tenant='${foreignTenant}';
    INSERT INTO study_tenant_access (id,tenant_id,study_id,access_role)
    VALUES (gen_random_uuid(),'${foreignTenant}','${study}','reader'); COMMIT;`)
  expect((await request.post(path, { data: rows })).status()).toBe(401)
  expect((await request.post(path, { headers: noOrganization, data: rows })).status()).toBe(403)
  expect((await request.post(path, { headers: denied, data: rows })).status()).toBe(404)
  for (const invalid of [
    { observations: rows },
    [rows[0], { ...rows[1], observationUnitDbId: otherPlot }],
    [rows[0], { ...rows[1], observationVariableDbId: randomUUID() }],
    [rows[0], { ...rows[1], value: 'NaN' }],
    [rows[0], rows[0]],
  ]) {
    const failure = await request.post(path, { headers, data: invalid })
    expect(failure.status()).toBe(400)
    expect((await failure.json()).metadata.status).toContainEqual(expect.objectContaining({ messageType: 'ERROR' }))
  }
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM observations;
    SELECT count(*) FROM field_measurement_batches; ROLLBACK;`)).toBe('0\n0')

  const batch = randomUUID()
  const submission = { headers: { ...headers, 'Idempotency-Key': batch }, data: rows }
  const response = await request.post(path, submission)
  expect(response.status(), await response.text()).toBe(200)
  const observations: ExchangeObservation[] = (await response.json()).result.data
  expect(observations).toHaveLength(4)
  expect(observations.map(({ value, unit }) => [value, unit])).toEqual([
    ['75', 'cm'], ['3', 'tillers'], ['76', 'cm'], ['4', 'tillers'],
  ])
  // The recorder's export must stay identifiable after a colleague corrects a reading.
  const baseline = await request.get(`/api/v2/phenotyping/studies/${study}/measurements.csv`, { headers })
  const baselineId = baseline.headers()['x-study-export-id']
  expect(baselineId).toMatch(/^[a-f0-9-]{36}$/)
  const baselineHash = createHash('sha256').update(await baseline.body()).digest('hex')
  const baselinePath = `/api/v2/phenotyping/studies/${study}/measurement-exports/${baselineId}`
  const initialCheck = await request.get(baselinePath, { headers })
  expect(initialCheck.status()).toBe(200)
  expect(initialCheck.headers()['cache-control']).toBe('no-store')
  expect(await initialCheck.json()).toMatchObject({
    id: baselineId, study_id: study, csv_sha256: baselineHash, measurement_count: 4,
    changed: 0, missing: 0, added: 0, actor_subject: expect.any(String), recorded_at_ms: expect.any(Number),
  })
  expect((await request.get(baselinePath)).status()).toBe(401)
  expect((await request.get(baselinePath, { headers: noOrganization })).status()).toBe(403)
  expect((await request.get(baselinePath, { headers: denied })).status()).toBe(404)
  expect((await request.get(baselinePath.replace(study, otherStudy), { headers })).status()).toBe(404)
  const creationPath = `${nativeObservations}/${observations[0].observationDbId}/creation`
  const source = await request.get(creationPath, { headers })
  expect(source.status()).toBe(200)
  const creation = await source.json()
  expect(creation).toMatchObject({ actor: { email, issuer: 'local', subject: expect.any(String) }, batch: { id: batch, source: 'brapi' } })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT r.actor->>'subject', (extract(epoch FROM r.recorded_at) * 1000)::bigint
    FROM field_measurement_batches r WHERE r.id='${batch}'; ROLLBACK;`)).toBe(`${creation.actor.subject}|${creation.recorded_at_ms}`)
  expect((await request.get(creationPath)).status()).toBe(401)
  expect((await request.get(creationPath, { headers: noOrganization })).status()).toBe(403)
  expect((await request.get(creationPath, { headers: denied })).status()).toBe(404)
  const replay = await request.post(path, submission)
  expect(replay.status()).toBe(200)
  expect((await replay.json()).result.data).toEqual(observations)
  expect((await request.post(path, { ...submission, data: [{ ...rows[0], value: '76' }, ...rows.slice(1)] })).status()).toBe(400)
  expect((await request.get(`${path}/${observations[0].observationDbId}`, { headers: denied })).status()).toBe(404)
  expect((await (await request.get(path, { headers: denied, params: { studyDbId: study } })).json()).result.data).toEqual([])

  const filtered = await request.get(path, {
    headers, params: { studyDbId: study, observationVariableDbId: variables[0].id, pageSize: 1, page: 1 },
  })
  expect(filtered.status()).toBe(200)
  const payload = await filtered.json()
  expect(payload.metadata.pagination).toMatchObject({ totalCount: 2, pageSize: 1, currentPage: 1, totalPages: 2 })
  expect(payload.result.data).toHaveLength(1)
  const observation = payload.result.data[0]
  expect(observation).toEqual(observations[2])
  const empty = await request.get(path, {
    headers, params: { studyDbId: study, observationVariableDbId: variables[0].id, pageSize: 1, page: 2 },
  })
  expect(await empty.json()).toMatchObject({
    metadata: { pagination: { totalCount: 2, pageSize: 1, currentPage: 2, totalPages: 2 } },
    result: { data: [] },
  })
  const native = await request.get(`/api/v2/phenotyping/observations/${observation.observationDbId}`, { headers })
  expect(native.status()).toBe(200)
  expect(await native.json()).toMatchObject({ observation_unit_id: observation.observationUnitDbId, value: observation.value, unit: 'cm' })

  await signInThroughBrowser(page, reviewer, password)
  const firstMeasurementRead = await openAuditedPlot(page, study, plots[0])
  const reading = page.getByRole('listitem').filter({ hasText: 'Plant height · 75 cm' })
  await reading.getByRole('button', { name: 'Correct', exact: true }).click()
  await page.getByLabel('Corrected Value (cm)', { exact: true }).fill('75.5')
  await page.getByLabel('Reason for Correction').fill(exchangeCorrectionReason)
  await page.getByRole('button', { name: 'Save Correction' }).click()
  const history = page.getByRole('region', { name: 'Correction history' })
  await expect(history).toContainText(exchangeCorrectionReason)
  await expect(history).toContainText(reviewer)
  await expect(history).toContainText(`Created by ${email}`)
  await expect(history).toContainText('BrAPI batch')
  const correctedReplay = await request.post(path, submission)
  expect(correctedReplay.status()).toBe(200)
  expect((await correctedReplay.json()).result.data).toEqual(observations)
  const state: ExchangeState = { tenant, reviewer, recorder: email, study, batch,
    batchCreatedAtMs: creation.recorded_at_ms, plots, observations, firstMeasurementRead,
    baselineExport: { id: baselineId, hash: baselineHash } }
  await history.screenshot({ path: info.outputPath('brapi-fieldbook-correction.png'), animations: 'disabled' })
  await page.getByRole('button', { name: 'Batch History', exact: true }).click()
  const receipt = page.getByRole('listitem').filter({ has: page.getByText(email, { exact: true }) })
  await expect(receipt).toContainText('BrAPI')
  await receipt.getByRole('button', { name: 'View Batch', exact: true }).click()
  const readings = receipt.getByRole('table', { name: 'Batch Readings' })
  await expect(readings.getByRole('row')).toHaveCount(5)
  await receipt.screenshot({ path: info.outputPath('brapi-fieldbook-receipt.png'), animations: 'disabled' })
  if (pilot) {
    const recorderContext = await browser.newContext({ baseURL })
    try {
      const recorderPage = await recorderContext.newPage()
      await signInThroughBrowser(recorderPage, email, password)
      state.linkedPilot = await createLinkedPilotRecords(request, recorderPage, info, headers, denied, accession, plots, outsider)
      if (extendedPilot) {
        const extended = await createExtendedPilotRecords(request, headers, state.linkedPilot, study, email, recorderPage)
        const plot = state.linkedPilot.wells[0].plot
        const pngPath = process.env.BREEDING_PLOT_IMAGE_PNG
        expect(pngPath, 'Requires the isolated plot image fixture').toBeTruthy()
        await recorderPage.goto(`/studies/${study}?view=field&plot=${plot}`)
        const uploaded = await submitPlotImage(recorderPage, pngPath!)
        expect(uploaded.status()).toBe(201)
        await expect(recorderPage.getByText('Plot image saved.', { exact: true })).toBeVisible()
        const collection = await request.get(imageCollection(study, plot), { headers })
        expect(collection.status()).toBe(200)
        const images = await collection.json()
        expect(images).toHaveLength(1)
        const { id, uploaded_at_ms: uploadedAt } = images[0]
        expect(id).toMatch(/^[a-f0-9-]{36}$/)
        expect(uploadedAt).toBeGreaterThan(0)
        state.extendedPilot = { ...extended, plotImage: { id, uploadedAt } }
      }
    } finally {
      await recorderContext.close()
    }
  }
  await reconcileExchange(page, request, password, state, info)
  if (process.env.BREEDING_EXCHANGE_STATE) {
    await writeFile(process.env.BREEDING_EXCHANGE_STATE, JSON.stringify(state), { mode: 0o600 })
  }
})

test('reconciles the fieldbook after API restart', async ({ page, request }, info) => {
  const { BREEDING_EXCHANGE_STATE: path, BREEDING_EXCHANGE_PASSWORD: password } = process.env
  test.skip(!path || !password, 'Requires the paired isolated PostgreSQL run')
  const state: ExchangeState = JSON.parse(await readFile(path!, 'utf8'))
  await signInThroughBrowser(page, state.reviewer, password!)
  const receipt = await openAuditedPlot(page, state.study, state.plots[0])
  expect(measurementRead(state, receipt).revisions).toContainEqual({
    measurement_id: state.observations[0].observationDbId, revision: 1,
  })
  const current = page.getByRole('listitem').filter({ hasText: 'Plant height · 75.5 cm' })
  await expect(current).toBeVisible()
  await current.getByRole('button', { name: 'History', exact: true }).click()
  const history = page.getByRole('region', { name: 'Correction history' })
  await expect(history).toContainText(`Created by ${state.recorder}`)
  await expect(history).toContainText('BrAPI batch')
  await expect(history).toContainText(exchangeCorrectionReason)
  await expect(history).toContainText(state.reviewer)
  if (state.linkedPilot) {
    await history.screenshot({ path: info.outputPath('linked-fieldbook-history.png'), animations: 'disabled' })
  }
  await reconcileExchange(page, request, password!, state, info)
})

test('pilot users can edit breeding records and save a private field measurement', async ({ page, browser, request, baseURL }, info) => {
  expect(postgres('SELECT NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname = current_user;')).toBe('t')
  const prefix = 'BREEDING-' + randomUUID()
  const password = randomUUID()
  const accounts = ['alpha', 'beta', 'unaffiliated'].map(name => ({
    email: `${name}-${prefix.toLowerCase()}@example.test`,
    name: `${prefix}-${name}`,
    tenant: randomUUID(),
    organization: randomUUID(),
  }))
  for (const { email, name } of accounts) {
    expect((await request.post('/api/auth/register', { data: { email, name, password } })).ok()).toBeTruthy()
  }
  const [alpha, beta, unaffiliated] = accounts
  for (const account of [alpha, beta]) {
    postgres(`
      BEGIN;
      INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
      VALUES ('${account.organization}', '${account.name}', 'local', '${account.organization}', '${account.tenant}', 'active');
      INSERT INTO memberships (id, user_id, organization_id, role, status)
      SELECT gen_random_uuid(), id, '${account.organization}', 'admin', 'active' FROM users WHERE email = '${account.email}';
      INSERT INTO membership_permissions (membership_id, permission)
      SELECT id, permission FROM memberships
      CROSS JOIN (VALUES ('germplasm:accession:write'), ('germplasm:accession:read')) AS grants(permission)
      WHERE organization_id = '${account.organization}';
      COMMIT;
    `)
  }
  const alphaHeaders = await signIn(request, alpha.email, password)
  const betaHeaders = await signIn(request, beta.email, password)
  const noTenant = await signIn(request, unaffiliated.email, password)

  async function create(path: string, headers: Headers, data: object) {
    const response = await request.post('/api/v2' + path, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }

  const programName = `${alpha.name} program`
  const trialName = `${alpha.name} trial`
  await signInThroughBrowser(page, alpha.email, password)
  await page.goto('/programs/new')
  await page.getByLabel('Program Name').fill(programName)
  await page.getByLabel('Abbreviation').fill('WHEAT')
  await page.getByLabel('Objective').fill('Improve yield stability')
  const saveProgram = page.waitForResponse(r => new URL(r.url()).pathname === '/api/v2/core/programs' && r.request().method() === 'POST')
  await page.getByRole('button', { name: /Create Program/ }).click()
  const programResponse = await saveProgram
  expect(programResponse.status()).toBe(200)
  const { id: alphaProgram } = await programResponse.json()
  await page.getByRole('link', { name: programName, exact: true }).click()
  await expect(page.getByText('Improve yield stability', { exact: true })).toBeVisible()
  await page.getByRole('link', { name: /Create Trial/ }).click()
  await expect(page.getByLabel('Program', { exact: true })).toHaveValue(alphaProgram)
  await page.getByLabel('Trial Name').fill(trialName)
  await page.getByLabel('Description', { exact: true }).fill('Compare replicated plots')
  await page.getByLabel('Trial Type').fill('Yield')
  await page.getByLabel('Crop', { exact: true }).fill('Wheat')
  await page.getByLabel('Start Date').fill('2026-11-20')
  await page.getByLabel('End Date').fill('2027-05-14')
  const saveTrial = page.waitForResponse(r => new URL(r.url()).pathname === '/api/v2/core/trials' && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Create Trial', exact: true }).click()
  const trialResponse = await saveTrial
  expect(trialResponse.status()).toBe(200)
  const { id: alphaTrial } = await trialResponse.json()
  await page.getByRole('button', { name: 'View Trial' }).click()
  await expect(page.getByRole('heading', { name: trialName })).toBeVisible()
  await page.reload()
  await expect(page.getByText('Compare replicated plots', { exact: true })).toBeVisible()
  await expect(page.getByText('2027-05-14', { exact: true })).toBeVisible()
  await expect(page.getByText(programName, { exact: true })).toBeVisible()

  await create('/trials/programs', alphaHeaders, { name: `${alpha.name} second program` })
  const betaProgram = await create('/programs', betaHeaders, { name: `${beta.name} program` })
  const study = await create('/core/studies', alphaHeaders, { name: `${alpha.name} study`, program_id: alphaProgram })
  await create('/core/trials', alphaHeaders, { name: `${alpha.name} second trial` })
  const betaTrial = await create('/trials', betaHeaders, { name: `${beta.name} trial` })
  const betaTrialResult = await request.get(`/brapi/v2/trials/${betaTrial}`, { headers: betaHeaders })
  expect(betaTrialResult.status()).toBe(200)
  expect((await betaTrialResult.json()).result.active).toBeNull()

  for (const [resource, id, aliases] of [
    ['programs', alphaProgram, ['/core/programs', '/programs', '/trials/programs']],
    ['trials', alphaTrial, ['/core/trials', '/trials']],
    ['studies', study, ['/core/studies', '/studies', '/trials/studies']],
  ] as const) {
    const brapi = '/brapi/v2/' + resource
    expect((await request.get(brapi)).status()).toBe(401)
    expect((await request.get(brapi, { headers: noTenant })).status()).toBe(403)
    expect((await request.get(`${brapi}/${id}`, { headers: betaHeaders })).status()).toBe(404)
    const list = await request.get(brapi, { headers: betaHeaders, params: { tenant_id: alpha.tenant, pageSize: 1 } })
    expect(list.status()).toBe(200)
    const betaList = await list.json()
    expect(betaList.metadata.pagination.totalCount).toBe(resource === 'studies' ? 0 : 1)
    expect(JSON.stringify(betaList.result)).not.toContain(alpha.name)
    for (const alias of aliases) {
      expect((await request.get(`/api/v2${alias}/${id}`, { headers: betaHeaders })).status()).toBe(404)
    }
  }

  for (const [path, data] of [
    ['/api/v2/core/studies', { name: 'Foreign program link', program_id: alphaProgram }],
    ['/api/v2/germplasm/crossing-projects', { name: 'Foreign program link', program_id: alphaProgram }],
    ['/api/v2/core/trials', { name: 'Foreign study link', study_id: study }],
    ['/api/v2/core/trials', { name: 'Foreign program link', program_id: alphaProgram }],
  ] as const) {
    expect((await request.post(path, { headers: betaHeaders, data })).status()).toBe(400)
  }
  for (const alias of ['/api/v2/trials', '/api/v2/core/trials']) {
    expect((await request.put(`${alias}/${alphaTrial}`, { headers: betaHeaders, data: { name: 'Foreign update' } })).status()).toBe(404)
    expect((await request.delete(`${alias}/${alphaTrial}`, { headers: betaHeaders })).status()).toBe(404)
  }
  expect((await request.put(`/api/v2/trials/${alphaTrial}`, {
    headers: alphaHeaders, data: { name: `${alpha.name} trial updated`, study_id: study },
  })).status()).toBe(200)
  const invalidDates = await request.post('/api/v2/core/trials', {
    headers: alphaHeaders,
    data: { name: 'Backwards dates', start_date: '2027-05-14', end_date: '2026-11-20' },
  })
  expect(invalidDates.status()).toBe(400)
  expect(invalidDates.headers()['content-type']).toBe('application/json')
  expect((await invalidDates.json()).error.message).toContain('end date')

  for (const resource of ['programs', 'trials']) {
    const search = `/brapi/v2/search/${resource}`
    const sync = await request.post(search, { headers: betaHeaders, data: {} })
    expect(sync.status()).toBe(200)
    expect(JSON.stringify((await sync.json()).result.data)).toContain(beta.name)
    const queued = await request.post(search, { headers: alphaHeaders, data: {} })
    expect(queued.status(), 'Test backend must set BRAPI_SEARCH_SYNC_MAX_RESULTS=1').toBe(202)
    const path = `${search}/${(await queued.json()).result.searchResultsDbId}`
    expect((await request.get(path, { headers: betaHeaders })).status()).toBe(404)
    await expect.poll(async () => (await request.get(path, { headers: alphaHeaders })).status()).toBe(200)
    const items = (await (await request.get(path, { headers: alphaHeaders })).json()).result.data
    expect(items).toHaveLength(2)
    expect(JSON.stringify(items)).not.toContain(beta.name)
  }

  const counts = `SELECT (SELECT count(*) FROM programs), (SELECT count(*) FROM trials), (SELECT count(*) FROM studies);`
  expect(postgres(counts)).toBe('0|0|0')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${alpha.tenant}'; ${counts} ROLLBACK;`)).toBe('2|2|1')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${beta.tenant}'; ${counts} ROLLBACK;`)).toBe('1|1|0')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${alpha.tenant}';
    SELECT abbreviation, objective FROM programs WHERE id = '${alphaProgram}';
    SELECT name, program_id, study_id, description, trial_type, common_crop_name, start_date, end_date, active
    FROM trials WHERE id = '${alphaTrial}';
    ROLLBACK;`)).toBe(
    `WHEAT|Improve yield stability\n${alpha.name} trial updated|${alphaProgram}|${study}|Compare replicated plots|Yield|Wheat|2026-11-20|2027-05-14|t`,
  )
  postgres(`BEGIN;
    SET LOCAL app.current_tenant = '${beta.tenant}';
    DO $$
    BEGIN
      INSERT INTO trials (id, name, tenant_id, program_id)
      VALUES (gen_random_uuid(), 'Foreign program', '${beta.tenant}', '${alphaProgram}');
      RAISE EXCEPTION 'A cross-organization program link was accepted';
    EXCEPTION WHEN foreign_key_violation THEN
      NULL;
    END $$;
    ROLLBACK;
  `)
  const legacyJob = randomUUID()
  postgres(`BEGIN;
    SET LOCAL app.current_tenant = '${beta.tenant}';
    INSERT INTO brapi_search_jobs (id, tenant_id, subject, issuer, entity, filter, status, created_at, expires_at)
    SELECT '${legacyJob}', '${beta.tenant}', id::text, 'local', 'programs', '{}', 'completed',
      extract(epoch FROM now())::bigint, extract(epoch FROM now())::bigint + 60
    FROM users WHERE email = '${beta.email}';
    INSERT INTO brapi_search_results (job_id, tenant_id, ordinal, payload)
    VALUES ('${legacyJob}', '${beta.tenant}', 0, '{"programName":"${alpha.name}"}');
    COMMIT;
  `)
  expect((await request.get('/brapi/v2/search/programs/' + legacyJob, { headers: betaHeaders })).status()).toBe(403)

  await page.goto(`/programs/${alphaProgram}/edit`)
  await expect(page.getByLabel('Program Name')).toHaveValue(programName)
  await page.getByLabel('Objective').fill('Improve yield and lodging resistance')
  await page.getByRole('button', { name: /Save Changes/ }).click()
  await expect(page.getByText('Improve yield and lodging resistance', { exact: true })).toBeVisible()

  await page.goto(`/trials/${alphaTrial}`)
  await page.getByRole('link', { name: 'Edit Trial' }).click()
  await expect(page.getByLabel('Program', { exact: true })).toHaveValue(alphaProgram)
  await page.getByLabel('Description', { exact: true }).fill('Compare replicated plots in the west field')
  await page.getByRole('button', { name: 'Save Trial' }).click()
  await page.getByRole('button', { name: 'View Trial' }).click()
  await expect(page.getByText('Compare replicated plots in the west field', { exact: true })).toBeVisible()

  const location = randomUUID()
  const season = randomUUID()
  postgres(`INSERT INTO locations (id, name, country) VALUES ('${location}', 'West research field', 'India');
    INSERT INTO seasons (id, name, year) VALUES ('${season}', 'Main season', 2027);`)
  await page.getByRole('link', { name: 'New Study' }).click()
  await expect(page.getByLabel('Trial', { exact: true })).toHaveValue(alphaTrial)
  await page.getByLabel('Study Code').fill('HEIGHT-1')
  await page.getByLabel('Study Name').fill('West field study')
  await page.getByLabel('Location (optional)').selectOption(location)
  await page.getByLabel('Season (optional)').selectOption(season)
  const studyWrite = page.waitForResponse(r => new URL(r.url()).pathname === '/api/v2/core/studies' && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Create Study' }).click()
  const studySave = await studyWrite
  expect(studySave.status()).toBe(200)
  const savedStudy = await studySave.json()
  const { id: pilotStudyId } = savedStudy
  expect(savedStudy).toMatchObject({ trial_id: alphaTrial, location_id: location, season_id: season })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${alpha.tenant}';
    SELECT trial_id, location_id, season_id FROM studies WHERE id = '${pilotStudyId}'; ROLLBACK;`))
    .toBe(`${alphaTrial}|${location}|${season}`)
  await page.waitForURL(url => url.pathname === `/studies/${pilotStudyId}`)
  grantStudyEditor(alpha.email, alpha.tenant, pilotStudyId)
  await page.getByRole('button', { name: 'Logout', exact: true }).click()
  await page.waitForURL(/\/login(?:[/?#]|$)/)
  await signInThroughBrowser(page, alpha.email, password)
  await page.goto(`/studies/${pilotStudyId}`)
  await expect(page.getByRole('link', { name: 'West research field' })).toBeVisible()
  await expect(page.getByText('Main season 2027', { exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('study-site-and-season.png'), animations: 'disabled' })
  await page.getByRole('tab', { name: 'Field Measurements' }).click()

  const accessionNumber = `${prefix}-ACC`
  const accessionId = await create('/seed-bank/accessions', alphaHeaders, { number: accessionNumber, name: 'Pilot wheat' })
  await page.getByLabel('Plot Name').fill('Plot A1')
  await page.getByLabel('Search Seed Bank Accessions').fill(accessionNumber)
  await page.getByLabel('Accession', { exact: true }).selectOption(accessionId)
  const plotWrite = page.waitForResponse(r => new URL(r.url()).pathname === '/api/v2/phenotyping/observation-units' && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Assign Plot' }).click()
  const plotSave = await plotWrite
  expect(plotSave.status()).toBe(200)
  const { id: plotId } = await plotSave.json()
  const brapiPlots = `/brapi/v2/observationunits?studyDbId=${pilotStudyId}&pageSize=1`
  const plotCollection = await request.get(brapiPlots, { headers: alphaHeaders })
  expect(plotCollection.ok()).toBeTruthy()
  expect(await plotCollection.json()).toMatchObject({
    metadata: { pagination: { totalCount: 1, totalPages: 1 } },
    result: { data: [{ observationUnitDbId: plotId, observationUnitName: 'Plot A1', studyDbId: pilotStudyId, germplasmDbId: accessionId }] },
  })
  const otherOrganization = await request.get(brapiPlots, { headers: betaHeaders })
  expect(otherOrganization.ok()).toBeTruthy()
  expect((await otherOrganization.json()).result.data).toEqual([])

  const traitPath = '/api/v2/phenotyping/field-traits'
  await page.getByRole('button', { name: 'Add Trait and Unit' }).click()
  await page.getByLabel('Trait Name', { exact: true }).fill('Plant height')
  await page.getByLabel('Standard Unit').fill('cm')
  const traitWrite = page.waitForResponse(r => new URL(r.url()).pathname === traitPath && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Trait', exact: true }).click()
  const traitSaved = await traitWrite
  expect(traitSaved.status()).toBe(200)
  const { id: fieldTraitId } = await traitSaved.json()
  await expect(page.getByLabel('Trait', { exact: true })).toHaveValue(fieldTraitId)
  await page.getByLabel('Value (cm)', { exact: true }).fill('81.5')
  const observationPath = '/api/v2/phenotyping/observations'
  const measurementWrite = page.waitForResponse(r => new URL(r.url()).pathname === observationPath && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Measurement' }).click()
  const measured = await measurementWrite
  expect(measured.status()).toBe(200)
  const { id: observationId } = await measured.json()
  await expect(page.getByText('Plant height · 81.5 cm', { exact: true })).toBeVisible()
  await page.reload()
  await expect(page.getByText('Plant height · 81.5 cm', { exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: new RegExp(accessionNumber) })).toBeVisible()

  const payload = measured.request().postDataJSON()
  const replay = await request.post(observationPath, { headers: alphaHeaders, data: payload })
  expect(replay.status()).toBe(200)
  expect((await replay.json()).id).toBe(observationId)
  expect((await request.post(observationPath, { headers: alphaHeaders, data: { ...payload, value: '99' } })).status()).toBe(409)
  expect((await request.post(observationPath, { headers: betaHeaders, data: payload })).status()).toBe(404)
  expect((await request.get(`${observationPath}/${observationId}`, { headers: betaHeaders })).status()).toBe(404)
  expect((await request.get(`/brapi/v2/observations/${observationId}`, { headers: betaHeaders })).status()).toBe(404)
  expect((await request.get(`/brapi/v2/studies/${pilotStudyId}`, { headers: betaHeaders })).status()).toBe(404)
  expect((await request.put(`/api/v2/core/programs/${alphaProgram}`, { headers: betaHeaders, data: { name: 'Foreign edit' } })).status()).toBe(404)
  expect((await request.patch(`/api/v2/core/trials/${alphaTrial}`, { headers: betaHeaders, data: { name: 'Foreign edit' } })).status()).toBe(404)
  expect((await request.post('/api/v2/core/studies', { headers: betaHeaders, data: { name: 'Foreign trial', trial_id: alphaTrial } })).status()).toBe(400)
  expect((await request.post('/api/v2/phenotyping/observation-units', {
    headers: betaHeaders, data: { name: 'Foreign plot', study_id: pilotStudyId, accession_id: accessionId },
  })).status()).toBe(404)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${alpha.tenant}';
    SELECT o.trait_name, o.value, o.unit, a.number, u.name, s.code, t.name, t.description, p.objective
    FROM observations o JOIN observation_units u ON (u.tenant_id, u.id, u.accession_id) = (o.tenant_id, o.observation_unit_id, o.accession_id)
    JOIN accessions a ON (a.tenant_id, a.id) = (u.tenant_id, u.accession_id)
    JOIN studies s ON (s.tenant_id, s.id) = (u.tenant_id, u.study_id)
    JOIN trials t ON (t.tenant_id, t.id) = (s.tenant_id, s.trial_id)
    JOIN programs p ON (p.tenant_id, p.id) = (t.tenant_id, t.program_id)
    WHERE o.id = '${observationId}';
    SELECT count(*) FROM observations WHERE observation_unit_id = '${plotId}';
    ROLLBACK;`)).toBe(
    `Plant height|81.5|cm|${accessionNumber}|Plot A1|HEIGHT-1|${trialName} updated|Compare replicated plots in the west field|Improve yield and lodging resistance\n1`,
  )

  const secondPlotId = await create('/phenotyping/observation-units', alphaHeaders, {
    name: '=Plot A2, west', study_id: pilotStudyId, accession_id: accessionId,
  })
  const thirdAccession = await create('/seed-bank/accessions', alphaHeaders, {
    number: `${prefix}-ACC-2`, name: 'Pilot wheat line 2',
  })
  const thirdPlotId = await create('/phenotyping/observation-units', alphaHeaders, {
    name: 'Plot A3', study_id: pilotStudyId, accession_id: thirdAccession,
  })
  await create('/phenotyping/observations', alphaHeaders, {
    request_id: randomUUID(), observation_unit_id: secondPlotId,
    trait_name: 'Growth, "daily"', value: '-3.5', unit: 'cm',
  })

  await page.reload()
  await expect(page.getByLabel('Plot', { exact: true })).toHaveValue(plotId)
  await page.getByLabel('Trait', { exact: true }).selectOption(fieldTraitId)
  await page.getByLabel('Value (cm)', { exact: true }).fill('78.0')
  await page.getByRole('button', { name: 'Save Measurement', exact: true }).click()
  await expect(page.getByText('Plant height · 78.0 cm', { exact: true })).toBeVisible()
  await page.getByLabel('Plot', { exact: true }).selectOption(secondPlotId)
  await expect(page.getByText('Growth, "daily" · -3.5 cm', { exact: true })).toBeVisible()
  await expect(page.getByLabel('Trait', { exact: true })).toHaveValue(fieldTraitId)
  await page.getByLabel('Value (cm)', { exact: true }).fill('79.2')
  const secondWrite = page.waitForResponse(r => new URL(r.url()).pathname === observationPath && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Measurement', exact: true }).click()
  expect((await secondWrite).status()).toBe(200)
  await expect(page.getByText('Plant height · 79.2 cm', { exact: true })).toBeVisible()

  const wrongUnitTrait = await create('/phenotyping/field-traits', alphaHeaders, { name: 'Legacy height', unit: 'mm' })
  const wrongUnitObservation = await create('/phenotyping/observations', alphaHeaders, {
    request_id: randomUUID(), observation_unit_id: plotId, field_trait_id: wrongUnitTrait, value: '816',
  })
  const unitCorrection = await request.post(`${observationPath}/${wrongUnitObservation}/corrections`, {
    headers: alphaHeaders, data: {
      request_id: randomUUID(), expected_revision: 0, observation_unit_id: plotId,
      field_trait_id: fieldTraitId, value: '81.6', reason: 'Converted the source reading from mm to cm',
    },
  })
  expect(unitCorrection.status()).toBe(200)
  expect(await unitCorrection.json()).toMatchObject({ unit: 'cm', trait_name: 'Plant height', revision: 1 })

  await page.getByLabel('Plot', { exact: true }).selectOption(plotId)
  const reading = page.getByRole('listitem').filter({ hasText: 'Plant height · 81.5 cm' })
  await reading.getByRole('button', { name: 'Correct', exact: true }).click()
  await page.getByLabel('Corrected Plot', { exact: true }).selectOption(thirdPlotId)
  await page.getByLabel('Corrected Value (cm)', { exact: true }).fill('82.5')
  await page.getByLabel('Reason for Correction').fill('Corrected the plot and reading from the field notes')
  const correctionPath = `${observationPath}/${observationId}/corrections`
  const correctionWrite = page.waitForResponse(r => new URL(r.url()).pathname === correctionPath && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Correction' }).click()
  const correction = await correctionWrite
  expect(correction.status()).toBe(200)
  expect(await correction.json()).toMatchObject({
    id: observationId, observation_unit_id: thirdPlotId, accession_id: thirdAccession,
    value: '82.5', field_trait_id: fieldTraitId, revision: 1,
  })
  await expect(page.getByLabel('Plot', { exact: true })).toHaveValue(thirdPlotId)
  await page.reload()
  await expect(page.getByText('Plant height · 82.5 cm', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'History', exact: true }).click()
  const historyPanel = page.getByRole('region', { name: 'Correction history' })
  await expect(historyPanel).toContainText('Plot A1 · Plant height · 81.5 cm')
  await expect(historyPanel).toContainText('Plot A3 · Plant height · 82.5 cm')
  await expect(historyPanel).toContainText('Corrected the plot and reading from the field notes')
  await expect(historyPanel).toContainText(alpha.email)
  const historyResult = await request.get(correctionPath, { headers: alphaHeaders })
  expect(historyResult.status()).toBe(200)
  const [auditEntry] = await historyResult.json()
  expect(Math.abs(Date.now() - auditEntry.changed_at_ms)).toBeLessThan(60_000)

  const changed = correction.request().postDataJSON()
  expect((await request.post(correctionPath, { headers: alphaHeaders, data: changed })).status()).toBe(200)
  expect((await request.post(correctionPath, { headers: alphaHeaders, data: { ...changed, request_id: randomUUID() } })).status()).toBe(409)
  expect((await request.post(correctionPath, { headers: betaHeaders, data: changed })).status()).toBe(404)
  expect((await request.get(correctionPath, { headers: betaHeaders })).status()).toBe(404)
  expect(await (await request.get(traitPath, { headers: betaHeaders })).json()).toEqual([])
  expect((await request.post(traitPath, { headers: alphaHeaders, data: { name: 'plant height', unit: 'mm' } })).status()).toBe(409)
  expect((await request.post(observationPath, { headers: alphaHeaders, data: payload })).status()).toBe(200)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${alpha.tenant}';
    SELECT count(*), max(before_snapshot->>'value'), max(after_snapshot->>'value')
    FROM field_measurement_corrections WHERE observation_id='${observationId}';
    ROLLBACK;`)).toBe('1|81.5|82.5')

  // Reconcile the exported study against the pilot field notes for all three plots.
  const downloadReady = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export Study CSV' }).click()
  const download = await downloadReady
  expect(download.suggestedFilename()).toBe('study-HEIGHT-1-measurements.csv')
  const csv = await readFile(await download.path(), 'utf8')
  const exported = JSON.parse(execFileSync('python3', ['-c', `
import csv, json, sys
print(json.dumps([[row[key] for key in ["plot_name", "accession_number", "trait", "value", "unit"]]
    for row in csv.DictReader(sys.stdin)]))
`], { input: csv, encoding: 'utf8' }))
  expect(exported).toHaveLength(5)
  expect(exported).toEqual(expect.arrayContaining([
    ['Plot A1', accessionNumber, 'Plant height', '78.0', 'cm'],
    ['Plot A1', accessionNumber, 'Plant height', '81.6', 'cm'],
    ["'=Plot A2, west", accessionNumber, 'Plant height', '79.2', 'cm'],
    ["'=Plot A2, west", accessionNumber, 'Growth, "daily"', '-3.5', 'cm'],
    ['Plot A3', `${prefix}-ACC-2`, 'Plant height', '82.5', 'cm'],
  ]))

  const betaContext = await browser.newContext({ baseURL })
  try {
    const betaPage = await betaContext.newPage()
    await signInThroughBrowser(betaPage, beta.email, password)
    await betaPage.goto('/programs')
    await expect(betaPage.getByText(`${beta.name} program`, { exact: true })).toBeVisible()
    await expect(betaPage.getByText(programName, { exact: true })).toHaveCount(0)
    await betaPage.goto('/trials')
    await expect(betaPage.getByText(`${beta.name} trial`, { exact: true })).toBeVisible()
    await expect(betaPage.getByText(`${trialName} updated`, { exact: true })).toHaveCount(0)
    await betaPage.goto('/trials/new?programId=' + alphaProgram)
    await betaPage.getByLabel('Trial Name').fill('Attempt to link a foreign program')
    await expect(betaPage.getByText('Choose a program from your organization or select No program.')).toBeVisible()
    await expect(betaPage.getByRole('button', { name: 'Create Trial', exact: true })).toBeDisabled()
    await betaPage.getByLabel('Program', { exact: true }).selectOption(betaProgram)
    await expect(betaPage.getByRole('button', { name: 'Create Trial', exact: true })).toBeEnabled()
  } finally {
    await betaContext.close()
  }
})

test('two teammates can record, review, correct and export a fieldbook', async ({ browser, page, request, baseURL }, info) => {
  expect(postgres('SELECT NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname = current_user;')).toBe('t')
  const studyCode = `FIELD-${randomUUID()}`
  const password = randomUUID()
  const recorder = `recorder-${studyCode.toLowerCase()}@example.test`
  const reviewer = `reviewer-${studyCode.toLowerCase()}@example.test`
  const visitor = `visitor-${studyCode.toLowerCase()}@example.test`
  const outsider = `outside-${studyCode.toLowerCase()}@example.test`
  const tenant = randomUUID()
  const organization = randomUUID()
  const outsiderOrganization = randomUUID()
  const outsiderTenant = randomUUID()
  for (const email of [recorder, reviewer, visitor, outsider]) {
    expect((await request.post('/api/auth/register', { data: { email, name: email.split('@')[0], password } })).ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${organization}', '${studyCode}', 'local', '${organization}', '${tenant}', 'active'),
           ('${outsiderOrganization}', 'Foreign fieldbook fixture', 'local', '${outsiderOrganization}', '${outsiderTenant}', 'active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${organization}', 'member', 'active'
    FROM users WHERE email IN ('${recorder}', '${reviewer}');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${outsiderOrganization}', 'member', 'active' FROM users WHERE email = '${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'germplasm:accession:read' FROM memberships m
    WHERE m.organization_id IN ('${organization}', '${outsiderOrganization}');
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'germplasm:accession:write' FROM memberships m JOIN users u ON u.id = m.user_id
    WHERE m.organization_id = '${organization}' AND u.email = '${recorder}';
    COMMIT;`)

  const recorderHeaders = await signIn(request, recorder, password)
  const reviewerHeaders = await signIn(request, reviewer, password)
  const visitorHeaders = await signIn(request, visitor, password)
  const outsiderHeaders = await signIn(request, outsider, password)
  const reviewerIdentity = await request.get('/api/auth/me', { headers: reviewerHeaders })
  expect(await reviewerIdentity.json()).toMatchObject({ tenant_id: tenant, permissions: ['germplasm:accession:read'] })
  const outsiderIdentity = await request.get('/api/auth/me', { headers: outsiderHeaders })
  expect(await outsiderIdentity.json()).toMatchObject({ tenant_id: outsiderTenant, permissions: ['germplasm:accession:read'] })
  expect((await request.post('/api/v2/seed-bank/accessions', {
    headers: reviewerHeaders, data: { number: `${studyCode}-denied`, name: 'Outside reviewer permissions' },
  })).status()).toBe(403)

  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2${path}`, { headers: recorderHeaders, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }

  const program = await create('/core/programs', { name: `${studyCode} program` })
  const trial = await create('/core/trials', { name: `${studyCode} trial`, program_id: program })
  const study = await create('/core/studies', { name: `${studyCode} study`, code: studyCode, trial_id: trial })
  const accessionNumber = `${studyCode}-ACC`
  const accession = await create('/seed-bank/accessions', { number: accessionNumber, name: 'Synthetic fieldbook accession' })
  const traits = [
    { name: 'Plant height', unit: 'cm' },
    { name: 'Tiller count', unit: 'tillers' },
  ]
  const traitIds = await Promise.all(traits.map(trait => create('/phenotyping/field-traits', trait)))
  const plots = await Promise.all(['A1', 'A2', 'A3'].map(async (name, index) => ({
    name,
    values: [['81.5', '3'], ['79.2', '4'], ['80.1', '5']][index],
    id: await create('/phenotyping/observation-units', { name, study_id: study, accession_id: accession }),
  })))
  const studyUrl = `/studies/${study}?view=field`
  const observationPath = '/api/v2/phenotyping/observations'
  const plotLabel = { exact: true }
  let reviewedObservation = ''
  let reviewedInput: Record<string, unknown> = {}
  let originalCreation: unknown

  await signInThroughBrowser(page, recorder, password)
  await page.goto(`${studyUrl}&plot=${plots[0].id}`)
  await expect(page.getByLabel('Plot', plotLabel)).toHaveValue(plots[0].id)
  const entryStarted = Date.now()
  for (const plot of plots) {
    await page.getByLabel('Plot', plotLabel).selectOption(plot.id)
    await expect(page).toHaveURL(url => url.searchParams.get('plot') === plot.id)
    await expect(page.getByText('No measurements yet.', { exact: true })).toBeVisible()
    for (const [index, trait] of traits.entries()) {
      await page.getByLabel('Trait', { exact: true }).selectOption(traitIds[index])
      const input = page.getByLabel(`Value (${trait.unit})`, { exact: true })
      await input.fill(plot.values[index])
      await expect(input).toHaveValue(plot.values[index])
      const saved = page.waitForResponse(r => new URL(r.url()).pathname === observationPath && r.request().method() === 'POST', { timeout: 20_000 })
      await page.getByRole('button', { name: 'Save Measurement', exact: true }).click()
      const response = await saved
      expect(response.status()).toBe(200)
      const record = await response.json()
      expect(record).toMatchObject({ observation_unit_id: plot.id, field_trait_id: traitIds[index], value: plot.values[index] })
      const creation = await request.get(`${observationPath}/${record.id}/creation`, { headers: reviewerHeaders })
      expect(creation.status()).toBe(200)
      const created = await creation.json()
      expect(created).toMatchObject({ actor: { email: recorder }, recorded_at_ms: expect.any(Number) })
      await expect(page.getByText(`${trait.name} · ${plot.values[index]} ${trait.unit}`, { exact: true })).toBeVisible()
      await expect(input).toHaveValue('')
      if (plot.name === 'A2' && index === 0) {
        reviewedObservation = record.id
        reviewedInput = response.request().postDataJSON()
        originalCreation = created
      }
    }
  }
  const entryMs = Date.now() - entryStarted

  const correctionPath = `${observationPath}/${reviewedObservation}/corrections`
  const correctionInput = { request_id: randomUUID(), expected_revision: 0,
    observation_unit_id: plots[1].id, field_trait_id: traitIds[0], value: '80.2', reason: 'Confirmed against field notes' }
  const recorderCorrection = await request.post(correctionPath, { headers: recorderHeaders, data: correctionInput })
  expect(recorderCorrection.status()).toBe(403)
  const otherStudy = await create('/core/studies', { name: 'Other study editor assignment', trial_id: trial })
  grantStudyEditor(reviewer, tenant, otherStudy)
  expect((await request.post(correctionPath, { headers: reviewerHeaders, data: correctionInput })).status()).toBe(403)
  expect(await (await request.get(correctionPath, { headers: reviewerHeaders })).json()).toEqual([])
  grantStudyEditor(reviewer, tenant, study)
  const creationPath = `${observationPath}/${reviewedObservation}/creation`
  const reviewerContext = await browser.newContext({ baseURL })
  try {
    const reviewPage = await reviewerContext.newPage()
    await signInThroughBrowser(reviewPage, reviewer, password)
    await reviewPage.goto(`${studyUrl}&plot=${plots[1].id}`)
    await expect(reviewPage.getByText('Tiller count · 4 tillers', { exact: true })).toBeVisible()
    const original = reviewPage.getByRole('listitem').filter({ hasText: 'Plant height · 79.2 cm' })
    await original.getByRole('button', { name: 'Correct', exact: true }).click()
    await reviewPage.getByLabel('Corrected Value (cm)', { exact: true }).fill('80.2')
    await reviewPage.getByLabel('Reason for Correction').fill('Confirmed the value against the field notes')
    const recorded = reviewPage.waitForResponse(r => new URL(r.url()).pathname === correctionPath && r.request().method() === 'POST')
    await reviewPage.getByRole('button', { name: 'Save Correction' }).click()
    expect((await recorded).status()).toBe(200)
    const history = reviewPage.getByRole('region', { name: 'Correction history' })
    await expect(history.getByText(`Created by ${recorder}`, { exact: false })).toBeVisible()
    await expect(history).toContainText(reviewer)
    await expect(history).toContainText('A2 · Plant height · 79.2 cm')
    await expect(history).toContainText('A2 · Plant height · 80.2 cm')
    await expect(history).toContainText('Confirmed the value against the field notes')
    await history.screenshot({ path: info.outputPath('original-entry-and-correction.png'), animations: 'disabled' })

    const downloadReady = reviewPage.waitForEvent('download')
    await reviewPage.getByRole('button', { name: 'Export Study CSV' }).click()
    const download = await downloadReady
    expect(download.suggestedFilename()).toBe(`study-${studyCode}-measurements.csv`)
    const csv = await readFile(await download.path(), 'utf8')
    const rows = JSON.parse(execFileSync('python3', ['-c', `
import csv, json, sys
print(json.dumps(sorted([row[key] for key in ['plot_name', 'accession_number', 'trait', 'value', 'unit']]
    for row in csv.DictReader(sys.stdin))))
`], { input: csv, encoding: 'utf8' }))
    expect(rows).toEqual([
      ['A1', accessionNumber, 'Plant height', '81.5', 'cm'], ['A1', accessionNumber, 'Tiller count', '3', 'tillers'],
      ['A2', accessionNumber, 'Plant height', '80.2', 'cm'], ['A2', accessionNumber, 'Tiller count', '4', 'tillers'],
      ['A3', accessionNumber, 'Plant height', '80.1', 'cm'], ['A3', accessionNumber, 'Tiller count', '5', 'tillers'],
    ])
  } finally {
    await reviewerContext.close()
  }

  await page.goto(`${studyUrl}&plot=${plots[1].id}`)
  const corrected = page.getByRole('listitem').filter({ hasText: 'Plant height · 80.2 cm' })
  await expect(corrected).toBeVisible()
  await expect(corrected.getByRole('button', { name: 'Correct', exact: true })).toHaveCount(0)
  await expect(corrected.getByRole('button', { name: 'History', exact: true })).toBeVisible()
  postgres(`DELETE FROM membership_permissions p USING memberships m, users u, organizations o
    WHERE p.membership_id=m.id AND m.user_id=u.id AND m.organization_id=o.id
      AND u.email='${reviewer}' AND o.tenant_id='${tenant}' AND p.permission='phenotyping:study:${study}:correct';`)
  expect((await request.post(correctionPath, { headers: reviewerHeaders, data: {
    ...correctionInput, request_id: randomUUID(), expected_revision: 1, value: '80.3',
  } })).status()).toBe(403)
  expect(await (await request.get(correctionPath, { headers: reviewerHeaders })).json()).toHaveLength(1)
  expect((await request.get(correctionPath, { headers: visitorHeaders })).status()).toBe(403)
  expect((await request.get(creationPath, { headers: visitorHeaders })).status()).toBe(403)
  expect((await request.get(creationPath, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.post(observationPath, { headers: reviewerHeaders, data: reviewedInput })).status()).toBe(409)
  const retries = await Promise.all([1, 2].map(() =>
    request.post(observationPath, { headers: recorderHeaders, data: reviewedInput }),
  ))
  for (const replay of retries) {
    expect(replay.status()).toBe(200)
    expect(await replay.json()).toMatchObject({ id: reviewedObservation, value: '80.2', revision: 1 })
  }
  expect(await (await request.get(creationPath, { headers: reviewerHeaders })).json()).toEqual(originalCreation)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM observations;
    SELECT count(*) FROM field_measurement_creations;
    SELECT c.actor->>'email', c.actor->>'subject' = u.id::text, c.recorded_at IS NOT NULL
     FROM field_measurement_creations c JOIN users u ON u.email='${recorder}' WHERE c.observation_id='${reviewedObservation}';
    SELECT actor->>'email', before_snapshot->>'value', after_snapshot->>'value', revision
    FROM field_measurement_corrections WHERE observation_id = '${reviewedObservation}';
    ROLLBACK;`)).toBe(`6\n6\n${recorder}|t|t\n${reviewer}|79.2|80.2|1`)
  expect(postgres(`SELECT has_table_privilege('field_measurement_creations', 'SELECT')
    AND has_table_privilege('field_measurement_creations', 'INSERT')
    AND NOT has_any_column_privilege('field_measurement_creations', 'UPDATE')
    AND NOT has_table_privilege('field_measurement_creations', 'DELETE,TRUNCATE');
    SELECT count(*) FROM field_measurement_creations;`)).toBe('t\n0')
  if (process.env.BREEDING_FIELD_CREATION_STATE) {
    await writeFile(process.env.BREEDING_FIELD_CREATION_STATE, JSON.stringify({
      creationPath, originalCreation, recorder, reviewer, password, studyUrl: `${studyUrl}&plot=${plots[1].id}`,
    }), { mode: 0o600 })
  }
  console.log(`Fieldbook pilot ${studyCode} saved and confirmed six readings in ${entryMs} ms, using six individual submissions.`)
})

test('recovers individual measurement attribution after PostgreSQL and API restart', async ({ page, request }, info) => {
  const path = process.env.BREEDING_FIELD_CREATION_STATE
  test.skip(!path, 'Requires the isolated fieldbook restart harness.')
  const fixture = JSON.parse(await readFile(path!, 'utf8'))
  const headers = await signIn(request, fixture.reviewer, fixture.password)
  const creation = await request.get(fixture.creationPath, { headers })
  expect(creation.status()).toBe(200)
  expect(await creation.json()).toEqual(fixture.originalCreation)
  await signInThroughBrowser(page, fixture.reviewer, fixture.password)
  await page.goto(fixture.studyUrl)
  const row = page.getByRole('listitem').filter({ hasText: 'Plant height · 80.2 cm' })
  await row.getByRole('button', { name: 'History', exact: true }).click()
  const history = page.getByRole('region', { name: 'Correction history' })
  await expect(history.getByText(`Created by ${fixture.recorder}`, { exact: false })).toBeVisible()
  await expect(history).toContainText(fixture.reviewer)
  await history.screenshot({ path: info.outputPath('measurement-creation-after-restart.png'), animations: 'disabled' })
})

test('one batch saves a representative 24-reading field sheet atomically', async ({ page, request, browser, baseURL }, testInfo) => {
  const capture = process.env.BREEDING_ISOLATION_SCREENSHOTS === '1'
  const code = `BATCH-${randomUUID()}`
  const email = `${code.toLowerCase()}@example.test`
  const reviewer = `reviewer-${email}`
  const outsider = `outsider-${email}`
  const password = randomUUID()
  const tenant = randomUUID()
  const org = randomUUID()
  const otherOrg = randomUUID()
  const otherTenant = randomUUID()
  for (const account of [email, reviewer, outsider]) {
    expect((await request.post('/api/auth/register', { data: { email: account, name: account.split('@')[0], password } })).ok()).toBeTruthy()
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${org}', '${code}', 'local', '${org}', '${tenant}', 'active'),
           ('${otherOrg}', '${code}-other', 'local', '${otherOrg}', '${otherTenant}', 'active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${org}', 'member', 'active' FROM users WHERE email IN ('${email}', '${reviewer}');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, '${otherOrg}', 'member', 'active' FROM users WHERE email = '${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, 'germplasm:accession:read' FROM memberships
    WHERE organization_id IN ('${org}', '${otherOrg}');
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'germplasm:accession:write' FROM memberships m JOIN users u ON u.id=m.user_id
    WHERE m.organization_id = '${org}' AND u.email = '${email}';
    COMMIT;`)
  const headers = await signIn(request, email, password)
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2${path}`, { headers, data })
    expect(response.ok(), path).toBeTruthy()
    return (await response.json()).id as string
  }
  const program = await create('/core/programs', { name: code })
  const trial = await create('/core/trials', { name: code, program_id: program })
  const study = await create('/core/studies', { name: code, code, trial_id: trial })
  const baseline = await create('/core/studies', { name: 'Single saves', code: `${code}-SINGLE`, trial_id: trial })
  const accession = await create('/seed-bank/accessions', { number: code, name: 'Synthetic accession' })
  const traits = [
    { name: 'Plant height', unit: 'cm' },
    { name: 'Tiller count', unit: 'tillers' },
  ]
  const traitIds = await Promise.all(traits.map(trait => create('/phenotyping/field-traits', trait)))
  const sheet = []
  for (let number = 1; number <= 12; number++) {
    const name = `Plot ${String(number).padStart(2, '0')}`
    const input = { name, accession_id: accession }
    const batchPlot = await create('/phenotyping/observation-units', { ...input, study_id: study })
    const baselinePlot = await create('/phenotyping/observation-units', { ...input, study_id: baseline })
    for (const [index, trait] of traits.entries()) {
      sheet.push({ name, trait, batchPlot, baselinePlot, traitId: traitIds[index], value: String(index === 0 ? 75 + number : 2 + number % 5) })
    }
  }
  const observationPath = '/api/v2/phenotyping/observations'
  const start = Date.now()
  for (const row of sheet) {
    expect((await request.post(observationPath, { headers, data: {
      request_id: randomUUID(), observation_unit_id: row.baselinePlot, field_trait_id: row.traitId, value: row.value,
    } })).status()).toBe(200)
  }
  const sequentialMs = Date.now() - start

  const batchPath = observationPath + '/batch'
  const requestId = randomUUID()
  const invalid = { request_id: requestId, study_id: study, rows: [
    { observation_unit_id: sheet[0].batchPlot, field_trait_id: sheet[0].traitId, value: sheet[0].value },
    { observation_unit_id: sheet[1].batchPlot, field_trait_id: randomUUID(), value: sheet[1].value },
  ] }
  expect((await request.post(batchPath, { headers, data: invalid })).status()).toBe(400)
  expect(await (await request.get(observationPath, { headers, params: { observation_unit_id: sheet[0].batchPlot } })).json()).toEqual([])
  expect((await request.post(batchPath, { data: invalid })).status()).toBe(401)

  await signInThroughBrowser(page, email, password)
  await page.goto(`/studies/${study}?view=field&plot=${sheet[0].batchPlot}`)
  await page.getByRole('button', { name: 'Batch Entry', exact: true }).click()
  const text = ['Plot\tTrait\tValue', ...sheet.map(row => [row.name, row.trait.name, row.value].join('\t'))].join('\n')
  const paste = page.getByLabel('Paste Readings')
  await paste.fill(text + '\nMissing Plot\tPlant height\t80')
  await page.getByRole('button', { name: 'Preview Batch' }).click()
  await expect(page.getByText('Line 26. Choose an assigned plot in this study.')).toBeVisible()
  const save = page.getByRole('button', { name: 'Save 24 Readings' })
  await expect(save).toBeDisabled()
  const entryStart = Date.now()
  await paste.fill(text)
  await page.getByRole('button', { name: 'Preview Batch' }).click()
  const table = page.getByRole('table', { name: 'Batch Preview' })
  await expect(table.getByRole('row')).toHaveCount(25)
  const reviewStart = Date.now()
  await expect(table.getByRole('row').last()).toContainText('Plot 12Tiller count4tillers')
  if (capture) {
    await page.getByRole('region', { name: 'Batch measurement entry' })
      .screenshot({ path: testInfo.outputPath('01-batch-entry-preview.png') })
  }
  const responseReady = page.waitForResponse(res => new URL(res.url()).pathname === batchPath && res.request().method() === 'POST')
  await save.click()
  const batch = await responseReady
  expect(batch.status()).toBe(200)
  expect(await batch.json()).toEqual({ saved: 24 })
  await expect(page.getByText('Saved 24 readings.')).toBeVisible()
  const completed = Date.now()

  const submitted = batch.request().postDataJSON()
  const [retry, concurrentRetry] = await Promise.all([
    request.post(batchPath, { headers, data: submitted }),
    request.post(batchPath, { headers, data: submitted }),
  ])
  expect(retry.status()).toBe(200)
  expect(concurrentRetry.status()).toBe(200)
  expect((await request.post(batchPath, { headers, data: {
    ...submitted, rows: [{ ...submitted.rows[0], value: '77' }, ...submitted.rows.slice(1)],
  } })).status()).toBe(409)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM observations WHERE observation_unit_id IN (SELECT id FROM observation_units WHERE study_id='${study}');
    SELECT count(*), max(actor->>'email'), max(cardinality(observation_ids)) FROM field_measurement_batches WHERE study_id='${study}';
    ROLLBACK;`)).toBe(`24\n1|${email}|24`)

  grantStudyEditor(email, tenant, study)
  await page.getByRole('button', { name: 'Logout', exact: true }).click()
  await page.waitForURL(/\/login(?:[/?#]|$)/)
  await signInThroughBrowser(page, email, password)
  await page.goto(`/studies/${study}?view=field&plot=${sheet[0].batchPlot}`)
  const recorded = page.getByRole('listitem').filter({ hasText: 'Plant height · 76 cm' })
  await recorded.getByRole('button', { name: 'Correct', exact: true }).click()
  await page.getByLabel('Corrected Value (cm)', { exact: true }).fill('76.5')
  await page.getByLabel('Reason for Correction').fill('Confirmed against the field sheet')
  await page.getByRole('button', { name: 'Save Correction' }).click()
  await expect(page.getByRole('region', { name: 'Correction history' })).toContainText('76.5 cm')
  const historyPath = `/api/v2/phenotyping/studies/${study}/measurement-batches`
  const detailPath = `${historyPath}/${submitted.request_id}`
  const outsiderHeaders = await signIn(request, outsider, password)
  const outsiderIdentity = await request.get('/api/auth/me', { headers: outsiderHeaders })
  expect(await outsiderIdentity.json()).toMatchObject({ tenant_id: otherTenant })
  expect((await request.get(historyPath, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.get(detailPath, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.get(detailPath.replace(study, baseline), { headers })).status()).toBe(404)
  const firstBatchReading = postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT observation_ids[1] FROM field_measurement_batches WHERE id='${submitted.request_id}'; ROLLBACK;`)
  const batchCreationPath = `${observationPath}/${firstBatchReading}/creation`
  const batchCreation = await request.get(batchCreationPath, { headers })
  expect(batchCreation.status()).toBe(200)
  expect(await batchCreation.json()).toMatchObject({ actor: { email, issuer: 'local' },
    batch: { id: submitted.request_id, source: 'native' } })
  expect((await request.get(batchCreationPath, { headers: outsiderHeaders })).status()).toBe(404)
  const individualReading = postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT id FROM observations WHERE observation_unit_id='${sheet[0].baselinePlot}' AND field_trait_id='${sheet[0].traitId}';
    ROLLBACK;`)
  const individual = await request.get(`${observationPath}/${individualReading}/creation`, { headers })
  expect(individual.status()).toBe(200)
  const individualReceipt = await individual.json()
  expect(individualReceipt).toMatchObject({ actor: { email, issuer: 'local' } })
  expect(individualReceipt.batch).toBeUndefined()
  const reviewerContext = await browser.newContext({ baseURL })
  let csv: string
  try {
    const reviewPage = await reviewerContext.newPage()
    await signInThroughBrowser(reviewPage, reviewer, password)
    await reviewPage.goto(`/studies/${study}?view=field`)
    await reviewPage.getByRole('button', { name: 'Batch History', exact: true }).click()
    const receipt = reviewPage.getByRole('listitem').filter({ hasText: email })
    await expect(receipt).toContainText('24 readings')
    await expect(receipt.locator('time')).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}T/)
    await receipt.getByRole('button', { name: 'View Batch', exact: true }).click()
    const table = reviewPage.getByRole('table', { name: 'Batch Readings' })
    await expect(table.getByRole('row')).toHaveCount(25)
    const correctedRow = table.getByRole('row').filter({ hasText: 'Plot 01 · Plant height · 76 cm' })
    await expect(correctedRow.getByRole('cell').nth(1)).toHaveText('Plot 01 · Plant height · 76.5 cm')
    if (capture) {
      await reviewPage.setViewportSize({ width: 1440, height: 1360 })
      await receipt.screenshot({ path: testInfo.outputPath('02-batch-history.png') })
    }
    await correctedRow.getByRole('button', { name: 'View corrections for Plot 01, Plant height' }).click()
    const correction = reviewPage.getByRole('region', { name: 'Correction history' })
    await expect(correction).toContainText('Confirmed against the field sheet')
    await expect(correction).toContainText(`Created by ${email}`)
    await expect(correction).toContainText('Fieldbook batch')
    if (capture) {
      await correction.screenshot({ path: testInfo.outputPath('03-correction-history.png') })
    }
    const download = reviewPage.waitForEvent('download')
    await reviewPage.getByRole('button', { name: 'Export Study CSV' }).click()
    csv = await readFile(await (await download).path(), 'utf8')
  } finally {
    await reviewerContext.close()
  }
  const rows = JSON.parse(execFileSync('python3', ['-c', `
import csv, json, sys
print(json.dumps(sorted([row[key] for key in ['plot_name', 'trait', 'value', 'unit']]
    for row in csv.DictReader(sys.stdin))))
`], { input: csv, encoding: 'utf8' }))
  expect(rows).toEqual(sheet.map((row, index) => [row.name, row.trait.name, index === 0 ? '76.5' : row.value, row.trait.unit]))
  console.log(`24 separate API saves ${sequentialMs} ms. Batch paste to preview ${reviewStart - entryStart} ms. Automated review and save confirmation ${completed - reviewStart} ms.`)
})

test('accepts the synthetic cotton scientist workflow', async ({ page, request }) => {
  page.setDefaultTimeout(30_000)
  const baseURL = new URL(process.env.BREEDING_ISOLATION_BASE_URL ?? '')
  expect(baseURL.hostname).toBe('127.0.0.1')
  expect(postgres(`SELECT current_user='aum_runtime' AND NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname=current_user;`)).toBe('t')

  const password = randomUUID()
  async function researcher(label: string) {
    const email = `synthetic-cotton-${label}@example.test`
    const tenant = randomUUID()
    const organization = randomUUID()
    expect((await request.post('/api/auth/register', { data: { email, password, name: label } })).status()).toBe(200)
    // Bootstrap identity and grants only. All scientific records use application contracts.
    postgres(`BEGIN;
      INSERT INTO organizations (id,name,external_issuer,external_org_id,tenant_id,status)
        VALUES ('${organization}','Synthetic cotton ${label}','local','${organization}','${tenant}','active');
      INSERT INTO memberships (id,user_id,organization_id,role,status)
        SELECT gen_random_uuid(),id,'${organization}','member','active' FROM users WHERE email='${email}';
      INSERT INTO membership_permissions (membership_id,permission)
        SELECT id,permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read'),('germplasm:accession:write')) grants(permission)
        WHERE organization_id='${organization}'; COMMIT;`)
    return { email, tenant, headers: await signIn(request, email, password) }
  }
  const owner = await researcher('researcher')
  const outsider = await researcher('outsider')
  async function create(path: string, data: object) {
    const response = await request.post(`/api/v2/${path}`, { headers: owner.headers, data })
    expect(response.ok(), `${path}: ${response.status()} ${await response.text()}`).toBeTruthy()
    return (await response.json()).id as string
  }
  const trial = await create('core/trials', { name: `Synthetic ${cotton.crop} trial`, active: true })
  const study = await create('core/studies', { name: cotton.studyName, code: cotton.studyCode, trial_id: trial })
  const accessions = []
  for (const number of cotton.accessions) {
    accessions.push(await create('seed-bank/accessions', { number, name: `Synthetic ${cotton.crop} ${number}` }))
  }
  const plots = []
  for (const [index] of cotton.values.entries()) {
    const name = `Synthetic plot ${index + 1}`
    const accession = accessions[index % accessions.length]
    const id = await create('phenotyping/observation-units', { name, study_id: study, accession_id: accession })
    plots.push({ id, name, accession })
  }
  const trait = await create('phenotyping/traits', { name: cotton.trait })
  const method = await create('phenotyping/methods', { name: cotton.method, description: cotton.methodDescription })
  const scale = await create('phenotyping/scales', { name: cotton.scale, data_type: 'Numerical', unit: cotton.unit })
  const field = await create('phenotyping/field-traits', { name: cotton.trait, unit: cotton.unit })
  const variables = '/api/v2/phenotyping/standard-variables'
  const unitPath = '/api/v2/phenotyping/observation-units'
  const post = (path: string, data: object, headers = owner.headers) => request.post(path, { headers, data })
  const snapshot = (tenant: string) => postgres(`BEGIN READ ONLY; SET LOCAL app.current_tenant='${tenant}';
    SELECT (SELECT count(*) FROM variables WHERE tenant_id IS NOT NULL),
      (SELECT count(*) FROM field_trait_variables),
      (SELECT count(*) FROM observations), (SELECT count(*) FROM field_measurement_creations); ROLLBACK;`)
  const writes: string[] = []
  page.on('request', req => {
    const pathname = new URL(req.url()).pathname
    if (['POST', 'PUT', 'PATCH', 'DELETE'].includes(req.method()) &&
        /^\/api\/v2\/(phenotyp(?:e|ing)|ontology)\//.test(pathname)) writes.push(pathname)
  })
  const responseTo = (path: string) => page.waitForResponse(response =>
    new URL(response.url()).pathname === path && response.request().method() === 'POST')
  await signInThroughBrowser(page, owner.email, password)
  await page.goto('/ontologies')
  const source = PINNED_ONTOLOGIES.find(item => item.code === 'TO')!
  const ontology = execFileSync('curl', ['--fail', '--silent', '--show-error', '--max-time', '30', pinnedOntologyUrl(source)])
  await page.getByLabel('Or select downloaded file').setInputFiles({
    name: source.filename, mimeType: 'text/plain', buffer: ontology,
  })
  await expect(page.getByText(/native terms verified/)).toBeVisible()
  await page.getByLabel('Search identifier, name or synonym').fill('plant height')
  await page.getByLabel('Ontology search results').getByRole('button', { name: /^plant height TO:/i }).click()
  await expect(page.getByRole('heading', { name: 'plant height', exact: true })).toBeVisible()

  await page.goto('/variables')
  await page.getByRole('link', { name: 'Check Trait Dictionary' }).click()
  const file = page.getByLabel(/Excel template/i)
  await file.setInputFiles(await cottonWorkbook(true))
  await expect(page.getByText(/Correct the errors in the source workbook/)).toBeVisible()
  await expect(page.getByText('Duplicate from row 2.', { exact: true })).toHaveCount(2)
  await expect(page.getByRole('link', { name: /Prepare variable from worksheet row/ })).toHaveCount(0)
  expect(writes).toEqual([])
  expect(snapshot(owner.tenant)).toBe('0|0|0|0')

  await file.setInputFiles(await cottonWorkbook(false))
  await expect(page.getByText(/No blocking issues/)).toBeVisible()
  await page.getByRole('link', { name: 'Prepare variable from worksheet row 2' }).click()
  await expect(page.getByText('Review Trait Dictionary candidate')).toBeVisible()
  await expect(page.getByLabel('Variable name')).toHaveValue(variableName)
  await page.getByLabel('Vocabulary trait').selectOption({ label: cotton.trait })
  await page.getByLabel('Measurement method').selectOption({ label: cotton.method })
  await page.getByLabel('Numerical scale').selectOption({ label: `${cotton.scale} (cm)` })
  const recordVariable = page.getByRole('button', { name: 'Record Variable' })
  await expect(recordVariable).toBeDisabled()
  expect(writes).toEqual([])
  expect(snapshot(owner.tenant)).toBe('0|0|0|0')

  const definition = { name: variableName, trait_id: trait, method_id: method, scale_id: scale }
  expect((await post(variables, definition, {})).status()).toBe(401)
  for (const key of ['trait_id', 'method_id', 'scale_id']) {
    expect((await post(variables, { ...definition, [key]: randomUUID() })).status()).toBe(400)
  }
  expect(snapshot(owner.tenant)).toBe('0|0|0|0')
  await page.getByLabel(/I reviewed the source row/).check()
  const variableWrite = responseTo(variables)
  await recordVariable.click()
  const variableResponse = await variableWrite
  expect(variableResponse.ok(), await variableResponse.text()).toBeTruthy()
  const variable = (await variableResponse.json()).id as string
  const replay = await post(variables, definition)
  expect(replay.ok()).toBeTruthy()
  expect(await replay.json()).toMatchObject({ id: variable })
  expect((await post(variables, { ...definition, name: 'Conflicting synthetic replay' })).status()).toBe(409)
  expect((await request.get(`${variables}/${variable}`, { headers: outsider.headers })).status()).toBe(404)

  await page.getByRole('link', { name: 'Choose a study for observation collection' }).click()
  await page.getByRole('link', { name: cotton.studyName }).click()
  await page.getByRole('tab', { name: 'Field Measurements' }).click()
  await page.getByText('Standard observation variables', { exact: true }).click()
  await page.getByLabel('Unmapped field trait').selectOption(field)
  await page.getByLabel('Approved variable').selectOption(variable)
  await page.getByRole('button', { name: 'Link Variable' }).click()
  await expect(page.getByText('Variable linked for new readings.')).toBeVisible()
  const first = { request_id: randomUUID(), field_trait_id: field, observation_unit_id: plots[0].id, value: cotton.values[0] }
  expect((await post(nativeObservations, first, {})).status()).toBe(401)
  expect((await post(nativeObservations, first, outsider.headers)).status()).toBe(404)
  expect((await post(nativeObservations, { ...first, observation_unit_id: randomUUID() })).status()).toBe(404)
  expect((await request.get(`${unitPath}/${plots[0].id}`, { headers: outsider.headers })).status()).toBe(404)
  expect(snapshot(owner.tenant)).toBe('1|1|0|0')

  for (const [index, plot] of plots.entries()) {
    await test.step(`Record ${plot.name}`, async () => {
      await page.getByLabel('Plot', { exact: true }).selectOption(plot.id)
      await expect(page).toHaveURL(url => url.searchParams.get('plot') === plot.id)
      await expect(page.getByText('No measurements yet.', { exact: true })).toBeVisible()
      await page.getByLabel('Trait', { exact: true }).selectOption(field)
      await expect(page.getByText(cotton.method, { exact: true })).toBeVisible()
      const value = page.getByLabel('Value (cm)', { exact: true })
      await value.fill(cotton.values[index])
      await expect(value).toHaveValue(cotton.values[index])
      const pending = responseTo(nativeObservations)
      await value.press('Enter')
      const response = await pending
      expect(response.ok(), await response.text()).toBeTruthy()
      const recorded = await response.json()
      expect(recorded).toMatchObject({ observation_unit_id: plot.id, accession_id: plot.accession,
        variable_id: variable, value: cotton.values[index], unit: 'cm' })
      await expect(page.getByText(`${cotton.trait} · ${cotton.values[index]} cm`, { exact: true })).toBeVisible()
      await expect(value).toHaveValue('')
      if (index === 0) {
        const input = response.request().postDataJSON()
        const repeated = await post(nativeObservations, input)
        expect(repeated.ok()).toBeTruthy()
        expect(await repeated.json()).toMatchObject({ id: recorded.id })
        expect((await post(nativeObservations, { ...input, value: '99.9' })).status()).toBe(409)
        expect((await request.get(`${nativeObservations}/${recorded.id}`, { headers: outsider.headers })).status()).toBe(404)
      }
    })
  }

  await page.reload()
  for (const [index, plot] of plots.entries()) {
    await page.getByLabel('Plot', { exact: true }).selectOption(plot.id)
    await expect(page.getByText(`${cotton.trait} · ${cotton.values[index]} cm`, { exact: true })).toBeVisible()
  }
  expect(writes).toEqual([variables, `/api/v2/phenotyping/field-traits/${field}/variable`,
    ...plots.map(() => nativeObservations)])
  expect(snapshot(owner.tenant)).toBe('1|1|6|6')
  expect(snapshot(outsider.tenant)).toBe('0|0|0|0')
  expect(postgres(`BEGIN READ ONLY; SET LOCAL app.current_tenant='${owner.tenant}';
    SELECT u.name,o.value,o.unit,o.accession_id=u.accession_id,o.variable_id='${variable}',
      v.trait_id='${trait}' AND v.method_id='${method}' AND v.scale_id='${scale}',
      o.field_trait_id='${field}',u.study_id='${study}',c.actor->>'email'='${owner.email}'
    FROM observations o JOIN observation_units u ON (u.tenant_id,u.id)=(o.tenant_id,o.observation_unit_id)
    JOIN variables v ON v.id=o.variable_id
    JOIN field_measurement_creations c ON (c.tenant_id,c.observation_id)=(o.tenant_id,o.id)
    ORDER BY u.name; ROLLBACK;`)).toBe(plots.map((plot, index) =>
    `${plot.name}|${cotton.values[index]}|cm|t|t|t|t|t|t`).join('\n'))
})
