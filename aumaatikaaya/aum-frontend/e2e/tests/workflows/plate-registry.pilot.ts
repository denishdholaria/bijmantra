import { execFileSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { expect, test, type APIRequestContext, type Page } from '@playwright/test'

const rest = '/api/v2/genotyping/plates'
const brapi = '/brapi/v2/plates'

function database(sql: string) {
  const url = new URL(process.env.PLATE_PILOT_DATABASE_URL ?? '')
  const name = decodeURIComponent(url.pathname.slice(1))
  if (!['localhost', '127.0.0.1'].includes(url.hostname) || !/^aum_plates_pilot_[a-z0-9_]+$/.test(name)) {
    throw new Error('Use a dedicated local aum_plates_pilot_* PostgreSQL database.')
  }
  return execFileSync('psql', ['-XqAt', '-v', 'ON_ERROR_STOP=1'], {
    input: sql, encoding: 'utf8',
    env: {
      ...process.env, PGHOST: url.hostname, PGPORT: url.port || '5432', PGDATABASE: name,
      PGUSER: decodeURIComponent(url.username), PGPASSWORD: decodeURIComponent(url.password),
    },
  }).trim()
}

function statePath() {
  const path = process.env.PLATE_PILOT_STATE
  if (!path) throw new Error('Set PLATE_PILOT_STATE to a private fixture file.')
  return path
}

async function credentials(request: APIRequestContext, email: string, password: string) {
  const response = await request.post('/api/auth/login', { form: { username: email, password } })
  expect(response.status()).toBe(200)
  return { Authorization: 'Bearer ' + (await response.json()).access_token }
}

async function signIn(page: Page, email: string, password: string) {
  await page.goto('/login')
  await page.locator('input[type=email]').fill(email)
  await page.locator('input[type=password]').fill(password)
  const login = page.waitForResponse(response => new URL(response.url()).pathname === '/api/auth/login')
  await page.locator('button[type=submit]').click()
  expect((await login).status()).toBe(200)
  await page.waitForURL(/\/(gateway|dashboard)(?:[/?#]|$)/)
}

interface PlateMapFixture {
  plate: string
  tenant: string
  email: string
  reviewer: string
  password: string
  rows: { well: string; sample: string; accession: string; revision: number }[]
  manifest: { id: string; sha256: string; original: string; originalAccession: string; exportId: string; returnSha256: string }
  handoff?: { id: string; order_reference: string; export_receipt_id: string }
  labCsv?: string
  labReturn?: { source_sha256: string; lab_handoff_id: string }
}

const mapCorrectionReason = 'Verified the tube identifier on the original plate sheet'
const handoffLab = 'synthetic-lab'
const handoffOrder = 'PILOT-ORDER-0007'
const handoffAssay = 'Synthetic SNP assay'

function checkManifestExport(fixture: PlateMapFixture, reader: string, id: string) {
  expect(id).toMatch(/^[0-9a-f-]{36}$/)
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    SELECT e.manifest_id, e.plate_id, e.sha256, e.actor_issuer, e.actor_subject=u.id::text,
           e.recorded_at <= clock_timestamp()
    FROM plate_manifest_exports e CROSS JOIN users u WHERE e.id='${id}' AND u.email='${reader}';
    ROLLBACK;`)).toBe(`${fixture.manifest.id}|${fixture.plate}|${fixture.manifest.sha256}|local|t|t`)
}

async function verifyCurrentMap(request: APIRequestContext, page: Page, fixture: PlateMapFixture) {
  const { plate, tenant, rows, reviewer, password } = fixture
  const headers = await credentials(request, reviewer, password)
  const response = await request.get(`${rest}/${plate}/well-map.csv`, { headers })
  expect(response.status()).toBe(200)
  expect(response.headers()['cache-control']).toBe('no-store')
  const csv = await response.text()
  expect(csv.trim().split(/\r?\n/)).toEqual([
    'well,sample_id,accession_id,revision', ...rows.map(row => [row.well, row.sample, row.accession, row.revision].join(',')),
  ])
  const samples = await request.get('/brapi/v2/samples', { headers, params: { plateDbId: plate } })
  expect(samples.status()).toBe(200)
  const result = (await samples.json()).result.data
  expect(result).toHaveLength(12)
  expect(result).toEqual(expect.arrayContaining(rows.map(row => expect.objectContaining({
    plateDbId: plate, well: row.well, sampleDbId: row.sample, germplasmDbId: row.accession,
  }))))
  const browserDownload = page.waitForEvent('download', { timeout: 15_000 })
  await page.getByRole('button', { name: 'Export Plate Map CSV' }).click()
  expect(await readFile(await (await browserDownload).path(), 'utf8')).toBe(csv)
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT revision, assigned_by->>'email', reason FROM plate_well_corrections WHERE plate_id='${plate}' AND well='A1';
    SELECT actor->>'email', jsonb_array_length(rows), recorded_at IS NOT NULL FROM plate_map_events
    WHERE plate_id='${plate}' AND action='export' ORDER BY recorded_at DESC LIMIT 1; ROLLBACK;`))
    .toBe(`1|${reviewer}|${mapCorrectionReason}\n${reviewer}|12|t`)
}

test('previews and imports a 96-well plate map atomically', async ({ request, page, browser, baseURL }, info) => {
  const tenant = randomUUID()
  const organization = randomUUID()
  const email = `plate-map-${tenant}@example.test`
  const reviewer = `review-${email}`
  const reader = `reader-${email}`
  const outsider = `outsider-${email}`
  const foreign = randomUUID()
  const foreignOrganization = randomUUID()
  const password = randomUUID()
  for (const account of [email, reviewer, reader, outsider]) {
    expect((await request.post('/api/auth/register', {
      data: { email: account, name: 'Plate map fixture', password },
    })).ok()).toBeTruthy()
  }
  database(`BEGIN;
    INSERT INTO organizations (id,name,external_issuer,external_org_id,tenant_id,status)
    VALUES ('${organization}','Plate map fixture','local','${organization}','${tenant}','active'),
           ('${foreignOrganization}','Plate map outsider','local','${foreignOrganization}','${foreign}','active');
    INSERT INTO memberships (id,user_id,organization_id,role,status)
    SELECT gen_random_uuid(),id,'${organization}','member','active' FROM users WHERE email IN ('${email}','${reviewer}','${reader}');
    INSERT INTO memberships (id,user_id,organization_id,role,status)
    SELECT gen_random_uuid(),id,'${foreignOrganization}','member','active' FROM users WHERE email='${outsider}';
    INSERT INTO membership_permissions (membership_id,permission)
    SELECT m.id,permission FROM memberships m JOIN users u ON u.id=m.user_id
    CROSS JOIN (VALUES ('genotyping.read'),('genotyping.write'),
      ('germplasm:accession:read'),('germplasm:accession:write')) grants(permission)
    WHERE u.email IN ('${email}','${reviewer}','${outsider}');
    INSERT INTO membership_permissions (membership_id,permission)
    SELECT m.id,'genotyping.read' FROM memberships m JOIN users u ON u.id=m.user_id WHERE u.email='${reader}';
    INSERT INTO membership_permissions (membership_id,permission)
    SELECT m.id,'genotyping.lab_handoff.record' FROM memberships m JOIN users u ON u.id=m.user_id
    WHERE u.email IN ('${reviewer}','${outsider}');
    COMMIT;`)
  const headers = await credentials(request, email, password)
  const outsideHeaders = await credentials(request, outsider, password)
  const readerHeaders = await credentials(request, reader, password)
  const create = async (path: string, data: object, actor = headers) => {
    const response = await request.post(path, { headers: actor, data })
    expect(response.status(), await response.text()).toBe(200)
    return (await response.json()).id as string
  }
  const plate = await create(rest, { name: 'Bulk pilot plate', plate_format: 'PLATE_96', plate_barcode: tenant, sample_type: 'DNA' })
  const accession = await create('/api/v2/seed-bank/accessions', { number: tenant })
  const replacementAccession = await create('/api/v2/seed-bank/accessions', { number: `replacement-${tenant}` })
  const samplePath = '/api/v2/genotyping/samples'
  const sampleIds: string[] = []
  for (let i = 0; i < 12; i++) sampleIds.push(await create(samplePath, { name: `Bulk sample ${i + 1}`, germplasm_id: accession }))
  const replacement = await create(samplePath, { name: 'Bulk correction sample', germplasm_id: replacementAccession })
  const unlinked = await create(samplePath, { name: 'No accession sample' })
  const foreignSample = await create(samplePath, { name: 'Foreign sample' }, outsideHeaders)
  const sample = sampleIds[0]
  const imports = `${rest}/${plate}/well-imports`
  const columns = sampleIds.slice(0, 11).map((id, index) => [`A${index + 1}`, id])
  const csv = ['well,sample_id', `h12,${sampleIds[11]}`, ...columns.map(([well, id]) => ` ${well} ,${id}`)].join('\n') + '\n'
  const invalid = ['well,sample_id', `A1,${sample}`, `a01,${sample}`, `H13,${sample}`,
    `D4,${unlinked}`, `D5,${foreignSample}`].join('\n')
  const failures = await request.post(`${imports}/preview`, { headers, data: { csv: invalid } })
  expect(await failures.json()).toMatchObject({ ready: false, rows: [
    { errors: [] }, { errors: ['This well already appears in the file'] }, { errors: ['Choose a well from A1 to H12'] },
    { errors: ['This sample has no Seed Bank accession'] }, { errors: ['This sample is unavailable in the organization'] },
  ] })
  expect((await request.post(imports, { headers: readerHeaders, data: { csv, request_id: randomUUID() } })).status()).toBe(403)
  expect((await request.post(imports, { headers: outsideHeaders, data: { csv, request_id: randomUUID() } })).status()).toBe(404)
  expect((await request.get(`${rest}/${plate}/well-map.csv`, { headers: outsideHeaders })).status()).toBe(404)
  const preview = await request.post(`${imports}/preview`, { headers, data: { csv } })
  expect(preview.status(), await preview.text()).toBe(200)
  expect((await preview.json()).rows.map((row: { well: string }) => row.well)).toEqual(['H12', ...columns.map(([well]) => well)])
  await signIn(page, email, password)
  await page.goto('/plates')
  await page.getByRole('button', { name: 'Open Wells', exact: true }).click()
  const submissionManifests = page.getByRole('button', { name: 'Submission Manifests', exact: true })
  await submissionManifests.click()
  const section = page.getByRole('region', { name: 'Submission Manifests' })
  const readiness = section.getByRole('region', { name: 'Manifest readiness' })
  const review = section.getByRole('button', { name: 'Review Current Plate', exact: true })
  const freeze = section.getByRole('button', { name: 'Freeze Manifest', exact: true })
  await review.click()
  await expect(readiness).toContainText('0 of 96 wells assigned')
  await expect(readiness).toContainText('Assign a sample before freezing a manifest.')
  await expect(freeze).toBeDisabled()
  await submissionManifests.click()
  await page.getByRole('button', { name: 'Import Plate Map', exact: true }).click()
  const file = page.getByLabel('Plate Map CSV')
  await file.setInputFiles({ name: 'invalid.csv', mimeType: 'text/csv', buffer: Buffer.from(invalid) })
  await page.getByRole('button', { name: 'Preview Plate Map', exact: true }).click()
  const table = page.getByRole('table', { name: 'Plate Map Preview' })
  await expect(table).toContainText('This well already appears in the file')
  await expect(page.getByRole('button', { name: 'Import 5 Wells', exact: true })).toBeDisabled()
  await file.setInputFiles({ name: 'plate.csv', mimeType: 'text/csv', buffer: Buffer.from(csv) })
  await page.getByRole('button', { name: 'Preview Plate Map', exact: true }).click()
  await expect(table.getByRole('row')).toHaveCount(13)
  const save = page.waitForResponse(response => new URL(response.url()).pathname === imports)
  await table.screenshot({ path: info.outputPath('plate-map-preview.png'), animations: 'disabled' })
  await page.getByRole('button', { name: 'Import 12 Wells', exact: true }).click()
  const saved = await save
  const { request_id } = saved.request().postDataJSON()
  expect(saved.status(), await saved.text()).toBe(200)
  expect(await saved.json()).toMatchObject({ id: request_id, placed: 12 })
  await expect(page.getByText('Imported 12 wells.', { exact: true })).toBeVisible()
  expect((await request.post(imports, { headers, data: { csv, request_id } })).status()).toBe(200)
  expect((await request.post(imports, { headers, data: { csv: csv.replace('h12', 'h11'), request_id } })).status()).toBe(409)
  const rejected = randomUUID()
  expect((await request.post(imports, {
    headers, data: { csv: `well,sample_id\nb01,${sample}\nh12,${sample}\n`, request_id: rejected },
  })).status()).toBe(409)
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plate_well_assignments WHERE plate_id='${plate}';
    SELECT count(*) FROM plate_map_events WHERE id='${rejected}';
    SELECT actor->>'email',jsonb_array_length(rows),recorded_at IS NOT NULL
    FROM plate_map_events WHERE plate_id='${plate}' AND id='${request_id}' AND action='import'; ROLLBACK;`)).toBe(`12\n0\n${email}|12|t`)
  const contest = await create(rest, { name: 'Concurrent test plate', plate_format: 'PLATE_96', plate_barcode: `concurrent-${tenant}` })
  const competing = await Promise.all(['B1', 'B2'].map(well => request.post(`${rest}/${contest}/well-imports`, {
    headers, data: { csv: `well,sample_id\n${well},${sample}\nH12,${sample}\n`, request_id: randomUUID() },
  })))
  expect(competing.map(response => response.status()).sort()).toEqual([200, 409])
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plate_well_assignments WHERE plate_id='${contest}';
    SELECT count(*) FROM plate_map_events WHERE plate_id='${contest}'; ROLLBACK;`)).toBe('2\n1')

  const manifests = `${rest}/${plate}/submission-manifests`
  const previewResponse = await request.get(`${manifests}/preview`, { headers })
  expect(previewResponse.status(), await previewResponse.text()).toBe(200)
  const reviewed = await previewResponse.json()
  const expectedRows = [...columns, ['H12', sampleIds[11]]].map(([well, id]) => ({
    well, sample_id: id, accession_id: accession, revision: 0,
  }))
  expect(reviewed.snapshot).toEqual({ version: 1, plate_id: plate, rows: expectedRows })
  expect(reviewed.sha256).toBe(createHash('sha256').update(JSON.stringify(reviewed.snapshot)).digest('hex'))
  expect(await (await request.get(manifests, { headers })).json()).toEqual([])
  expect((await request.get(`${manifests}/preview`, { headers: outsideHeaders })).status()).toBe(404)
  expect((await request.post(manifests, {
    headers: readerHeaders, data: { request_id: randomUUID(), expected_sha256: reviewed.sha256 },
  })).status()).toBe(403)
  await submissionManifests.click()
  await review.click()
  await expect(readiness).toContainText('12 of 96 wells assigned')
  await expect(readiness).toContainText('12 distinct samples')
  await expect(readiness).toContainText('1 accession')
  await expect(readiness).toContainText(reviewed.sha256)
  await readiness.screenshot({ path: info.outputPath('plate-manifest-readiness.png'), animations: 'disabled' })
  await expect(section.getByRole('table', { name: 'Current Manifest Preview' }).getByRole('row')).toHaveCount(13)
  const freezing = page.waitForResponse(response => new URL(response.url()).pathname === manifests && response.request().method() === 'POST')
  await freeze.click()
  const frozenResponse = await freezing
  expect(frozenResponse.status()).toBe(200)
  const frozen = await frozenResponse.json()
  expect(frozen).toMatchObject({ snapshot: reviewed.snapshot, sha256: reviewed.sha256, actor: { email } })
  expect((await request.get(`${manifests}/${frozen.id}`, { headers: outsideHeaders })).status()).toBe(404)
  expect((await request.get(`${manifests}/${frozen.id}`, { headers: readerHeaders })).status()).toBe(200)
  const coveragePath = `${manifests}/${frozen.id}/reconciliation-coverage`
  const emptyCoverage = await request.get(coveragePath, { headers: readerHeaders })
  expect(emptyCoverage.status()).toBe(200)
  expect(emptyCoverage.headers()['cache-control']).toBe('no-store')
  expect(await emptyCoverage.json()).toEqual({ manifest_sha256: frozen.sha256, saved_files: 0,
    matched_wells: [], outstanding_wells: expectedRows.map(row => row.well) })
  expect((await request.get(coveragePath)).status()).toBe(401)
  expect((await request.get(coveragePath, { headers: outsideHeaders })).status()).toBe(404)
  const filePath = `${manifests}/${frozen.id}/snapshot.json`
  const manifestFile = await request.get(filePath, { headers: readerHeaders })
  expect(manifestFile.status()).toBe(200)
  expect(manifestFile.headers()['cache-control']).toBe('no-store')
  expect(manifestFile.headers()['content-disposition']).toContain(`plate-manifest-${frozen.id}.json`)
  expect(manifestFile.headers()['x-plate-manifest-sha256']).toBe(frozen.sha256)
  const exactBytes = Buffer.from(JSON.stringify({ version: 1, plate_id: plate, rows: expectedRows }), 'utf8')
  expect(await manifestFile.body()).toEqual(exactBytes)
  const exportId = manifestFile.headers()['x-plate-manifest-export-id']
  expect((await request.get(filePath)).status()).toBe(401)
  expect((await request.get(filePath, { headers: outsideHeaders })).status()).toBe(404)
  expect((await request.get(`${rest}/${contest}/submission-manifests/${frozen.id}/snapshot.json`, { headers })).status()).toBe(404)
  const head = await request.head(filePath, { headers: readerHeaders })
  expect(head.status()).toBe(200)
  expect(head.headers()['x-plate-manifest-export-id']).toBeUndefined()
  expect(database(`SELECT count(*) FROM plate_manifest_exports;
    SELECT has_table_privilege('plate_manifest_exports', 'SELECT')
      AND has_table_privilege('plate_manifest_exports', 'INSERT')
      AND NOT has_any_column_privilege('plate_manifest_exports', 'UPDATE')
      AND NOT has_table_privilege('plate_manifest_exports', 'DELETE,TRUNCATE');
    BEGIN; SET LOCAL app.current_tenant='${foreign}';
      SELECT count(*) FROM plate_manifest_exports; ROLLBACK;
    BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*) FROM plate_manifest_exports WHERE manifest_id='${frozen.id}'; ROLLBACK;`)).toBe('0\nt\n0\n1')
  expect(await (await request.get(manifests, { headers })).json()).toMatchObject([{ id: frozen.id }])
  const retryData = { request_id: frozen.id, expected_sha256: reviewed.sha256 }
  const retries = await Promise.all([1, 2].map(() => request.post(manifests, { headers, data: retryData })))
  for (const retry of retries) expect(await retry.json()).toEqual(frozen)

  const contestManifests = `${rest}/${contest}/submission-manifests`
  const contestPreview = await request.get(`${contestManifests}/preview`, { headers })
  expect(contestPreview.status()).toBe(200)
  const concurrent = { request_id: randomUUID(), expected_sha256: (await contestPreview.json()).sha256 }
  const simultaneous = await Promise.all([1, 2].map(() =>
    request.post(contestManifests, { headers, data: concurrent }),
  ))
  for (const response of simultaneous) expect(response.status(), await response.text()).toBe(200)
  const contestFrozen = await simultaneous[0].json()
  expect(contestFrozen).toEqual(await simultaneous[1].json())
  expect(await (await request.get(contestManifests, { headers })).json()).toHaveLength(1)
  const [contestWell] = contestFrozen.snapshot.rows
  const contestReturns = `${contestManifests}/${contestFrozen.id}/reconciliations`
  const contestReturn = { expected_sha256: contestFrozen.sha256, csv: `well,sample_id\n${contestWell.well},${contestWell.sample_id}\n` }
  const concurrentReturns = await Promise.all([1, 2].map(() =>
    request.post(contestReturns, { headers, data: contestReturn }),
  ))
  for (const response of concurrentReturns) expect(response.status(), await response.text()).toBe(200)
  expect(await concurrentReturns[0].json()).toEqual(await concurrentReturns[1].json())
  expect(await (await request.get(contestReturns, { headers })).json()).toHaveLength(1)
  const [firstCovered, subsequent] = contestFrozen.snapshot.rows
  // All newer files repeat the second well. The first well appears only in a receipt on the second history page.
  for (let index = 1; index <= 25; index++) {
    const saved = await request.post(contestReturns, { headers, data: {
      expected_sha256: contestFrozen.sha256, csv: `well,sample_id\n${' '.repeat(index)}${subsequent.well},${subsequent.sample_id}\n`,
    } })
    expect(saved.status(), await saved.text()).toBe(200)
  }
  const recent = await (await request.get(contestReturns, { headers })).json()
  expect(recent).toHaveLength(25)
  const oldest = createHash('sha256').update(contestReturn.csv).digest('hex')
  expect(recent).not.toEqual(expect.arrayContaining([expect.objectContaining({ source_sha256: oldest })]))
  const allPages = await request.get(`${contestManifests}/${contestFrozen.id}/reconciliation-coverage`, { headers })
  expect(allPages.status()).toBe(200)
  expect(await allPages.json()).toEqual({ manifest_sha256: contestFrozen.sha256, saved_files: 26,
    matched_wells: [firstCovered.well, subsequent.well], outstanding_wells: [] })
  const invalidDigestId = randomUUID()
  database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    INSERT INTO plate_submission_manifests (tenant_id,plate_id,id,sha256,snapshot,actor)
      SELECT tenant_id,plate_id,'${invalidDigestId}',repeat('0',64),snapshot,actor
      FROM plate_submission_manifests WHERE plate_id='${contest}' AND id='${contestFrozen.id}'; COMMIT;`)
  expect((await request.get(`${contestManifests}/${invalidDigestId}/snapshot.json`, { headers })).status()).toBe(500)
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM plate_manifest_exports WHERE manifest_id='${invalidDigestId}'; ROLLBACK;`)).toBe('0')

  const fixture: PlateMapFixture = {
    plate, tenant, email, reviewer, password,
    manifest: { id: frozen.id, sha256: frozen.sha256, original: sample, originalAccession: accession, exportId, returnSha256: '' },
    rows: [...columns, ['H12', sampleIds[11]]].map(([well, id]) => ({
      well, sample: well === 'A1' ? replacement : id,
      accession: well === 'A1' ? replacementAccession : accession, revision: well === 'A1' ? 1 : 0,
    })),
  }
  checkManifestExport(fixture, reader, exportId)
  await review.click()
  await expect(readiness).toContainText(reviewed.sha256)
  const colleagueContext = await browser.newContext({ baseURL })
  try {
    const colleague = await colleagueContext.newPage()
    await signIn(colleague, reviewer, password)
    await colleague.goto('/plates')
    await colleague.getByLabel('Search plates').fill('Bulk pilot plate')
    const openWells = colleague.getByRole('button', { name: 'Open Wells', exact: true })
    await expect(openWells).toHaveCount(1)
    await openWells.click()
    await colleague.getByRole('button', { name: 'Well A1 occupied', exact: true }).click()
    await colleague.getByRole('button', { name: 'Correct Assignment', exact: true }).click()
    await colleague.getByLabel('Replacement Sample').selectOption(replacement)
    await colleague.getByLabel('Correction Reason').fill(mapCorrectionReason)
    await colleague.getByRole('button', { name: 'Save Correction', exact: true }).click()
    await expect(colleague.getByText('Revision 1 saved.', { exact: true })).toBeVisible()
    const staleFreeze = page.waitForResponse(response => new URL(response.url()).pathname === manifests && response.request().method() === 'POST')
    await freeze.click()
    expect((await staleFreeze).status()).toBe(409)
    await expect(section.getByRole('alert')).toHaveText('The plate changed. Review the current assignments first.')
    await expect(readiness).toHaveCount(0)
    await expect(freeze).toHaveCount(0)
    await review.click()
    await expect(readiness).toContainText('2 accessions')
    await expect(readiness).not.toContainText(reviewed.sha256)
    await expect(freeze).toBeEnabled()
    expect(await (await request.post(manifests, { headers, data: retryData })).json()).toEqual(frozen)
    expect((await request.post(manifests, {
      headers: await credentials(request, reviewer, password), data: retryData,
    })).status()).toBe(409)
    expect((await request.post(`${manifests}/${frozen.id}/reconciliation-preview`, {
      headers: outsideHeaders, data: { expected_sha256: frozen.sha256, csv: `well,sample_id\nA1,${sample}\n` },
    })).status()).toBe(404)
    expect((await request.post(`${manifests}/${frozen.id}/reconciliation-preview`, {
      headers, data: { expected_sha256: '0'.repeat(64), csv: `well,sample_id\nA1,${sample}\n` },
    })).status()).toBe(409)
    const returned = `well,sample_id\nA1,${sample}\nA2,${sampleIds[1]}\nA3,${replacement}\nA4,${sampleIds[3]}\nA4,${sampleIds[3]}\nD4,${sample}\n`
    const reconciled = await request.post(`${manifests}/${frozen.id}/reconciliation-preview`, {
      headers, data: { expected_sha256: frozen.sha256, csv: returned },
    })
    expect(reconciled.status()).toBe(200)
    expect(await reconciled.json()).toMatchObject({
      plate_changed: true, matched: 2, unresolved_wells: expect.arrayContaining(['A3', 'A4']),
      rows: [
        { well: 'A1', accession_id: accession, errors: [] }, { well: 'A2', accession_id: accession, errors: [] },
        { well: 'A3', accession_id: null, errors: ['Returned sample does not match the frozen well'] },
        { well: 'A4', accession_id: null, errors: ['This well already appears in the file'] },
        { well: 'A4', accession_id: null, errors: ['This well already appears in the file'] },
        { well: 'D4', accession_id: null, errors: ['Well is absent from the frozen manifest'] },
      ],
    })
    const returns = `${manifests}/${frozen.id}/reconciliations`
    const validCsv = `\uFEFFwell,sample_id\r\nA1,${sample}\r\nA2,${sampleIds[1]}\r\n`
    const sourceSha = createHash('sha256').update(validCsv).digest('hex')
    const validInput = { expected_sha256: frozen.sha256, csv: validCsv }
    const reviewHeaders = await credentials(request, reviewer, password)
    expect((await request.post(returns, { headers: reviewHeaders, data: { ...validInput, csv: returned } })).status())
      .toBe(400)
    expect((await request.post(returns, { headers: reviewHeaders, data: { ...validInput, expected_sha256: '0'.repeat(64) } })).status())
      .toBe(409)
    expect((await request.post(returns, { headers: readerHeaders, data: validInput })).status()).toBe(403)
    expect((await request.get(returns, { headers: outsideHeaders })).status()).toBe(404)
    expect((await request.post(returns, { headers: outsideHeaders, data: validInput })).status()).toBe(404)
    expect(await (await request.get(returns, { headers: reviewHeaders })).json()).toEqual([])

    await colleague.getByRole('button', { name: 'Submission Manifests', exact: true }).click()
    await colleague.getByRole('button', { name: /Open Manifest/ }).click()
    const fileResponse = colleague.waitForResponse(response => new URL(response.url()).pathname === filePath)
    const fileDownload = colleague.waitForEvent('download')
    await colleague.getByRole('button', { name: 'Download Manifest JSON' }).click()
    const file = await fileDownload
    expect(file.suggestedFilename()).toBe(`plate-manifest-${frozen.id}.json`)
    await file.saveAs(info.outputPath(file.suggestedFilename()))
    expect(await readFile(info.outputPath(file.suggestedFilename()))).toEqual(exactBytes)
    const exportId = (await fileResponse).headers()['x-plate-manifest-export-id']
    checkManifestExport(fixture, reviewer, exportId)
    await expect(colleague.getByText(`Manifest export receipt ${exportId}`, { exact: true })).toBeVisible()
    const handoffPath = `${manifests}/${frozen.id}/lab-handoff`
    const handoffInput = {
      expected_sha256: frozen.sha256, lab_namespace: handoffLab,
      order_reference: handoffOrder, assay: handoffAssay, export_receipt_id: exportId,
    }
    const unrecorded = await request.get(handoffPath, { headers: readerHeaders })
    expect(unrecorded.status()).toBe(200)
    expect(await unrecorded.json()).toBeNull()
    expect((await request.post(handoffPath, { headers, data: handoffInput })).status()).toBe(403)
    expect((await request.get(handoffPath, { headers: outsideHeaders })).status()).toBe(404)
    expect((await request.post(handoffPath, { headers: outsideHeaders, data: handoffInput })).status()).toBe(404)
    expect((await request.post(handoffPath, { headers: reviewHeaders,
      data: { ...handoffInput, expected_sha256: '0'.repeat(64) },
    })).status()).toBe(409)
    expect((await request.post(handoffPath, { headers: reviewHeaders,
      data: { ...handoffInput, export_receipt_id: randomUUID() },
    })).status()).toBe(404)
    const handoffPanel = colleague.getByRole('region', { name: 'Lab handoff' })
    await handoffPanel.getByLabel('Lab namespace').fill(handoffLab)
    await handoffPanel.getByLabel('Lab order reference').fill(handoffOrder)
    await handoffPanel.getByLabel('Assay').fill(handoffAssay)
    await expect(handoffPanel).toHaveCount(1)
    await expect(handoffPanel.getByLabel('Export receipt ID')).toHaveValue(exportId)
    const handoffResponse = colleague.waitForResponse(item =>
      new URL(item.url()).pathname === handoffPath && item.request().method() === 'POST',
    )
    const sameHandoff = request.post(handoffPath, { headers: reviewHeaders, data: handoffInput })
    await handoffPanel.getByRole('button', { name: 'Record lab acknowledgement' }).click()
    const acknowledged = await handoffResponse
    expect(acknowledged.status(), await acknowledged.text()).toBe(200)
    const receipt = await acknowledged.json()
    expect(receipt).toMatchObject({
      manifest_id: frozen.id, manifest_sha256: frozen.sha256,
      lab_namespace: handoffLab, order_reference: handoffOrder, assay: handoffAssay,
      export_receipt_id: exportId, actor: { email: reviewer },
    })
    expect(await (await sameHandoff).json()).toEqual(receipt)
    expect(await (await request.post(handoffPath, { headers: reviewHeaders, data: handoffInput })).json()).toEqual(receipt)
    expect((await request.post(handoffPath, { headers: reviewHeaders,
      data: { ...handoffInput, order_reference: 'DIFFERENT-ORDER' },
    })).status()).toBe(409)
    expect(await (await request.get(handoffPath, { headers: readerHeaders })).json()).toEqual(receipt)
    expect(database(`SELECT count(*) FROM plate_lab_handoffs;
      BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT manifest_id, manifest_sha256, export_receipt_id, actor->>'email', count(*) OVER ()
      FROM plate_lab_handoffs WHERE plate_id='${plate}';
      SELECT NOT has_table_privilege('plate_lab_handoffs','UPDATE')
        AND NOT has_table_privilege('plate_lab_handoffs','DELETE,TRUNCATE');
      ROLLBACK;`)).toBe(`0\n${frozen.id}|${frozen.sha256}|${exportId}|${reviewer}|1\nt`)
    fixture.handoff = receipt
    await expect(handoffPanel.getByText(handoffOrder, { exact: true })).toBeVisible()
    await expect(handoffPanel).toHaveCount(1)
    await handoffPanel.screenshot({ path: info.outputPath('plate-lab-handoff.png'), animations: 'disabled' })
    await colleague.getByRole('region', { name: 'Submission Manifests' }).screenshot({
      path: info.outputPath('plate-manifest-download.png'), animations: 'disabled',
    })
    const returnPanel = colleague.getByRole('region', { name: 'Returned identities' })
    await expect(returnPanel.getByText('0 of 12 frozen wells matched across 0 saved files.', { exact: true })).toBeVisible()
    await returnPanel.getByLabel('Returned sample CSV').setInputFiles({
      name: 'lab-fixture.csv', mimeType: 'text/csv', buffer: Buffer.from(validCsv),
    })
    await returnPanel.getByRole('button', { name: 'Check Returned Samples' }).click()
    await expect(returnPanel.getByText('2 matched · 10 unresolved wells', { exact: true })).toBeVisible()
    const saving = colleague.waitForResponse(response =>
      new URL(response.url()).pathname === returns && response.request().method() === 'POST',
    )
    await returnPanel.getByRole('button', { name: 'Save Reconciliation' }).click()
    const savedResponse = await saving
    expect(savedResponse.status(), await savedResponse.text()).toBe(200)
    const savedReturn = await savedResponse.json()
    expect(savedReturn).toMatchObject({
      source_sha256: sourceSha, manifest_sha256: frozen.sha256, actor: { email: reviewer },
      report: { plate_changed: true, matched: 2, rows: [
        { well: 'A1', sample_id: sample, accession_id: accession },
        { well: 'A2', sample_id: sampleIds[1], accession_id: accession },
      ] },
    })
    expect(savedReturn.report.unresolved_wells).toHaveLength(10)
    expect(savedReturn.recorded_at_ms).toBeGreaterThan(0)
    await expect(returnPanel.getByText(sourceSha, { exact: true })).toBeVisible()
    const duplicate = await Promise.all([headers, reviewHeaders].map(replayHeaders =>
      request.post(returns, { headers: replayHeaders, data: validInput }),
    ))
    for (const replay of duplicate) {
      expect(replay.ok()).toBeTruthy()
      expect(await replay.json()).toEqual(savedReturn)
    }
    expect((await request.get(`${returns}/${sourceSha}`, { headers: outsideHeaders })).status()).toBe(404)
    expect(await (await request.get(`${returns}/${sourceSha}`, { headers: readerHeaders })).json()).toEqual(savedReturn)
    expect(await (await request.get(returns, { headers: readerHeaders })).json())
      .toEqual([{ source_sha256: sourceSha, matched: 2, recorded_at_ms: savedReturn.recorded_at_ms }])
    fixture.manifest.returnSha256 = sourceSha
    const firstOverview = returnPanel.getByText('2 of 12 frozen wells matched across 1 saved file.', { exact: true })
    await expect(firstOverview).toBeVisible()
    const nextFile = `well,sample_id\nH12,${sampleIds[11]}\nA3,${sampleIds[2]}\nA2,${sampleIds[1]}\n`
    await returnPanel.getByLabel('Returned sample CSV').setInputFiles({
      name: 'later-partial-return.csv', mimeType: 'text/csv', buffer: Buffer.from(nextFile),
    })
    await returnPanel.getByRole('button', { name: 'Check Returned Samples' }).click()
    await expect(returnPanel.getByText('3 matched · 9 unresolved wells', { exact: true })).toBeVisible()
    await expect(firstOverview).toBeVisible()
    await returnPanel.getByRole('button', { name: 'Save Reconciliation' }).click()
    await expect(returnPanel.getByText('4 of 12 frozen wells matched across 2 saved files.', { exact: true })).toBeVisible()
    const overview = await request.get(coveragePath, { headers: readerHeaders })
    expect(overview.status()).toBe(200)
    expect(await overview.json()).toEqual({ manifest_sha256: frozen.sha256, saved_files: 2,
      matched_wells: ['A1', 'A2', 'A3', 'H12'], outstanding_wells: expectedRows.slice(3, -1).map(row => row.well) })
    await returnPanel.screenshot({ path: info.outputPath('plate-return-coverage.png'), animations: 'disabled' })
    expect(database(`SELECT count(*) FROM plate_return_receipts;
      BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*) FROM plate_return_receipts WHERE plate_id='${plate}';
      SELECT r.actor->>'email', r.actor->>'subject'=u.id::text, r.recorded_at IS NOT NULL, r.report->>'matched'
      FROM plate_return_receipts r JOIN users u ON u.email='${reviewer}'
      WHERE r.plate_id='${plate}' AND r.manifest_id='${frozen.id}' AND r.source_sha256='${sourceSha}';
      SELECT has_table_privilege(current_user,'plate_return_receipts','SELECT')
         AND has_table_privilege(current_user,'plate_return_receipts','INSERT')
         AND NOT has_any_column_privilege(current_user,'plate_return_receipts','UPDATE')
         AND NOT has_table_privilege(current_user,'plate_return_receipts','DELETE,TRUNCATE');
      ROLLBACK;`)).toBe(`0\n2\n${reviewer}|t|t|2\nt`)
    expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT NOT has_table_privilege(current_user,'plate_submission_manifests','UPDATE')
         AND NOT has_table_privilege(current_user,'plate_submission_manifests','DELETE');
      SELECT count(*) FROM plate_submission_manifests WHERE plate_id='${plate}'; ROLLBACK;`)).toBe('t\n1')
    const labCsv = `well,sample_id,lab_namespace,order_reference,manifest_sha256\r\nA1,${sample},${handoffLab},${handoffOrder},${frozen.sha256}\r\nA2,${sampleIds[1]},${handoffLab},${handoffOrder},${frozen.sha256}\r\n`
    const labInput = { ...validInput, csv: labCsv, lab_handoff_id: receipt.id }
    const previewPath = `${manifests}/${frozen.id}/reconciliation-preview`
    const mismatches = [
      labCsv.replace(handoffOrder, 'WRONG-ORDER'),
      labCsv.replace(handoffLab, 'other-lab'),
      labCsv.replace(frozen.sha256, '0'.repeat(64)),
    ]
    for (const csv of mismatches) {
      expect((await request.post(previewPath, { headers: reviewHeaders, data: { ...labInput, csv } })).status()).toBe(409)
      expect((await request.post(returns, { headers: reviewHeaders, data: { ...labInput, csv } })).status()).toBe(409)
    }
    expect((await request.post(returns, { headers: reviewHeaders,
      data: { ...labInput, lab_handoff_id: randomUUID() },
    })).status()).toBe(404)
    expect((await request.post(returns, { headers: outsideHeaders, data: labInput })).status()).toBe(404)
    expect((await request.post(returns, { headers: readerHeaders, data: labInput })).status()).toBe(403)
    const wrongSample = labCsv.replace(sample, replacement)
    const unmatched = await request.post(previewPath, { headers: reviewHeaders, data: { ...labInput, csv: wrongSample } })
    expect(await unmatched.json()).toMatchObject({ matched: 1, rows: [
      { well: 'A1', errors: ['Returned sample does not match the frozen well'] }, { well: 'A2', errors: [] },
    ] })
    expect((await request.post(returns, { headers: reviewHeaders, data: { ...labInput, csv: wrongSample } })).status()).toBe(400)
    const scope = { headers: readerHeaders, params: { lab_handoff_id: receipt.id } }
    expect(await (await request.get(coveragePath, scope)).json()).toMatchObject({ saved_files: 0, matched_wells: [] })
    expect((await request.get(coveragePath, { ...scope, headers: outsideHeaders })).status()).toBe(404)
    expect((await request.get(returns, { ...scope, params: { lab_handoff_id: randomUUID() } })).status()).toBe(404)
    await returnPanel.getByLabel('Return format').selectOption('lab-order')
    await returnPanel.getByLabel('Returned sample CSV').setInputFiles({
      name: 'synthetic-order-return.csv', mimeType: 'text/csv', buffer: Buffer.from(labCsv),
    })
    await returnPanel.getByRole('button', { name: 'Check Returned Samples' }).click()
    await expect(returnPanel.getByText('2 matched · 10 unresolved wells', { exact: true })).toBeVisible()
    // Commit once, then simulate receiving a receipt for a different order.
    await colleague.route(url => url.pathname === returns, async route => {
      const response = await route.fetch()
      await route.fulfill({ response, json: { ...await response.json(), lab_handoff_id: randomUUID() } })
    }, { times: 1 })
    await returnPanel.getByRole('button', { name: 'Save Reconciliation' }).click()
    await expect(returnPanel.getByRole('alert')).toContainText('Could not verify')
    await expect(returnPanel.getByText('Reviewed by')).toHaveCount(0)
    const savedLabReturn = colleague.waitForResponse(item =>
      new URL(item.url()).pathname === returns && item.request().method() === 'POST',
    )
    await returnPanel.getByRole('button', { name: 'Save Reconciliation' }).click()
    const posted = await savedLabReturn
    expect(posted.status()).toBe(200)
    const orderReceipt = await posted.json()
    expect((await request.post(returns, { headers: reviewHeaders, data: { ...validInput, csv: labCsv } })).status()).toBe(409)
    const labSource = createHash('sha256').update(labCsv).digest('hex')
    expect(orderReceipt).toMatchObject({ lab_handoff_id: receipt.id, source_sha256: labSource,
      report: { matched: 2, rows: [{ accession_id: accession }, { accession_id: accession }] } })
    expect(await (await request.post(returns, { headers, data: labInput })).json()).toEqual(orderReceipt)
    expect(await (await request.get(coveragePath, { headers: readerHeaders, params: { lab_handoff_id: receipt.id } })).json())
      .toMatchObject({ saved_files: 1, matched_wells: ['A1', 'A2'] })
    expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*) FROM plate_return_receipts WHERE manifest_id='${frozen.id}';
      SELECT lab_handoff_id, count(*) FROM plate_return_receipts WHERE source_sha256='${labSource}' GROUP BY lab_handoff_id;
      ROLLBACK;`)).toBe(`3\n${receipt.id}|1`)
    fixture.labCsv = labCsv
    fixture.labReturn = orderReceipt
    await expect(returnPanel.getByText(handoffOrder, { exact: true })).toBeVisible()
    await returnPanel.screenshot({ path: info.outputPath('plate-lab-order-return.png'), animations: 'disabled' })
    await verifyCurrentMap(request, colleague, fixture)
    const history = colleague.getByRole('region', { name: 'Assignment History' })
    await expect(history).toContainText(mapCorrectionReason)
    await history.screenshot({ path: info.outputPath('plate-map-revision.png'), animations: 'disabled' })
  } finally {
    await colleagueContext.close()
  }
  if (process.env.PLATE_MAP_PILOT_STATE) {
    await writeFile(process.env.PLATE_MAP_PILOT_STATE, JSON.stringify(fixture), { mode: 0o600 })
  }
})

test('reconciles the imported plate map after the API restart', async ({ request, page }, info) => {
  const path = process.env.PLATE_MAP_PILOT_STATE
  test.skip(!path, 'Requires the paired isolated PostgreSQL run')
  const fixture: PlateMapFixture = JSON.parse(await readFile(path!, 'utf8'))
  await signIn(page, fixture.reviewer, fixture.password)
  await page.goto('/plates')
  await page.getByLabel('Search plates').fill('Bulk pilot plate')
  const openWells = page.getByRole('button', { name: 'Open Wells', exact: true })
  await expect(openWells).toHaveCount(1)
  await openWells.click()
  await expect(page.getByRole('button', { name: 'Well H12 occupied', exact: true })).toBeVisible()
  await verifyCurrentMap(request, page, fixture)
  await page.getByRole('button', { name: 'Submission Manifests', exact: true }).click()
  const region = page.getByRole('region', { name: 'Submission Manifests' })
  await region.getByRole('button', { name: /Open Manifest/ }).click()
  expect(fixture.handoff).toBeDefined()
  const handoffPanel = region.getByRole('region', { name: 'Lab handoff' })
  await expect(handoffPanel.getByText(handoffOrder, { exact: true })).toBeVisible()
  await expect(handoffPanel.getByText(fixture.handoff!.export_receipt_id, { exact: true })).toBeVisible()
  await expect(handoffPanel.getByText(fixture.reviewer, { exact: true })).toBeVisible()
  const handoff = await request.get(`${rest}/${fixture.plate}/submission-manifests/${fixture.manifest.id}/lab-handoff`, {
    headers: await credentials(request, fixture.reviewer, fixture.password),
  })
  expect(handoff.ok()).toBeTruthy()
  expect(await handoff.json()).toEqual(fixture.handoff)
  await handoffPanel.screenshot({ path: info.outputPath('plate-lab-handoff-after-restart.png'), animations: 'disabled' })
  await expect(region.getByText(fixture.manifest.sha256, { exact: true })).toBeVisible()
  const originalWell = region.getByRole('table', { name: 'Frozen Manifest' }).getByRole('row').filter({
    has: page.getByRole('cell', { name: 'A1', exact: true }),
  })
  await expect(originalWell).toContainText(fixture.manifest.original)
  await expect(originalWell).toContainText(fixture.manifest.originalAccession)
  const manifestFile = `${rest}/${fixture.plate}/submission-manifests/${fixture.manifest.id}/snapshot.json`
  const fileResponse = page.waitForResponse(response => new URL(response.url()).pathname === manifestFile)
  const fileDownload = page.waitForEvent('download')
  await region.getByRole('button', { name: 'Download Manifest JSON' }).click()
  const file = await fileDownload
  await file.saveAs(info.outputPath(file.suggestedFilename()))
  const bytes = await readFile(info.outputPath(file.suggestedFilename()))
  expect(createHash('sha256').update(bytes).digest('hex')).toBe(fixture.manifest.sha256)
  expect(JSON.parse(bytes.toString()).rows[0]).toMatchObject({ well: 'A1', sample_id: fixture.manifest.original, revision: 0 })
  checkManifestExport(fixture, `reader-${fixture.email}`, fixture.manifest.exportId)
  checkManifestExport(fixture, fixture.reviewer, (await fileResponse).headers()['x-plate-manifest-export-id'])
  const returnPanel = region.getByRole('region', { name: 'Returned identities' })
  await expect(returnPanel.getByText('4 of 12 frozen wells matched across 3 saved files.', { exact: true })).toBeVisible()
  expect(fixture.labReturn).toBeDefined()
  const returnReceipt = await request.get(`${rest}/${fixture.plate}/submission-manifests/${fixture.manifest.id}/reconciliations/${fixture.labReturn!.source_sha256}`, {
    headers: await credentials(request, fixture.reviewer, fixture.password),
  })
  expect(await returnReceipt.json()).toEqual(fixture.labReturn)
  await returnPanel.getByLabel('Return format').selectOption('lab-order')
  await expect(returnPanel.getByText('2 of 12 frozen wells matched across 1 saved file.', { exact: true })).toBeVisible()
  await returnPanel.getByRole('button', { name: /Open Saved Return.*· 2 matched/ }).click()
  await expect(returnPanel.getByText(handoffOrder, { exact: true })).toBeVisible()
  const original = returnPanel.getByLabel('Verify original return CSV')
  const returnFile = { name: 'order.csv', mimeType: 'text/csv' }
  await original.setInputFiles({ ...returnFile, buffer: Buffer.from(fixture.labCsv!.replaceAll('\r\n', '\n')) })
  await expect(returnPanel.getByText('File does not match the saved return.')).toBeVisible()
  await original.setInputFiles({ ...returnFile, buffer: Buffer.from(fixture.labCsv!) })
  await expect(returnPanel.getByText('File matches the saved return.')).toBeVisible()
  await returnPanel.screenshot({ path: info.outputPath('plate-lab-order-return-after-restart.png'), animations: 'disabled' })
  await returnPanel.getByLabel('Return format').selectOption('identity')
  await returnPanel.getByRole('button', { name: /^Open Saved Return · (?!lab order).*· 2 matched/ }).click()
  await expect(returnPanel.getByText('File matches the saved return.')).toHaveCount(0)
  await expect(returnPanel.getByText(fixture.manifest.returnSha256, { exact: true })).toBeVisible()
  await expect(returnPanel.getByText(fixture.reviewer, { exact: true })).toBeVisible()
  await expect(returnPanel.getByText('2 matched · 10 unresolved wells', { exact: true })).toBeVisible()
  await returnPanel.screenshot({ path: info.outputPath('saved-return-after-restart.png'), animations: 'disabled' })
  await region.getByLabel('Returned sample CSV').setInputFiles({
    name: 'returned.csv', mimeType: 'text/csv',
    buffer: Buffer.from(`well,sample_id\nA1,${fixture.manifest.original}\n`),
  })
  await region.getByRole('button', { name: 'Check Returned Samples', exact: true }).click()
  await expect(region.getByText('1 matched · 11 unresolved wells', { exact: true })).toBeVisible()
  await expect(region.getByText('The current plate differs from this manifest.', { exact: true })).toBeVisible()
  await region.getByRole('region', { name: 'Returned identities' }).screenshot({
    path: info.outputPath('plate-submission-manifest-after-restart.png'), animations: 'disabled',
  })

  const damagedId = randomUUID()
  // Model an inconsistent restored row without modifying the original manifest.
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    INSERT INTO plate_submission_manifests (tenant_id, plate_id, id, sha256, snapshot, actor)
    SELECT tenant_id, plate_id, '${damagedId}', sha256,
           jsonb_set(snapshot, '{rows}', jsonb_build_array(snapshot#>'{rows,0}')), actor
    FROM plate_submission_manifests WHERE plate_id='${fixture.plate}' AND id='${fixture.manifest.id}'
    RETURNING id; COMMIT;`)).toBe(damagedId)
  const manifests = `${rest}/${fixture.plate}/submission-manifests`
  const damaged = `${manifests}/${damagedId}`
  const reviewer = await credentials(request, fixture.reviewer, fixture.password)
  const owner = await credentials(request, fixture.email, fixture.password)
  const outsider = await credentials(request, `outsider-${fixture.email}`, fixture.password)
  const returned = {
    expected_sha256: fixture.manifest.sha256,
    csv: `well,sample_id\nA1,${fixture.manifest.original}\n`,
  }
  for (const route of ['reconciliations', 'reconciliation-preview']) {
    expect((await request.post(`${damaged}/${route}`, { headers: reviewer, data: returned })).status(), route).toBe(500)
    expect((await request.post(`${damaged}/${route}`, { headers: outsider, data: returned })).status(), route).toBe(404)
  }
  expect((await request.post(manifests, {
    headers: owner, data: { request_id: damagedId, expected_sha256: fixture.manifest.sha256 },
  })).status()).toBe(500)
  for (const suffix of ['', '/snapshot.json', '/lab-handoff', '/reconciliation-coverage', '/reconciliations',
    `/reconciliations/${fixture.manifest.returnSha256}`]) {
    const response = await request.get(damaged + suffix, { headers: reviewer })
    expect(response.status(), suffix).toBe(500)
    expect(response.headers()['x-plate-manifest-export-id']).toBeUndefined()
    expect((await request.get(damaged + suffix, { headers: outsider })).status(), suffix).toBe(404)
  }
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    SELECT count(*) FROM plate_return_receipts WHERE manifest_id='${damagedId}';
    SELECT count(*) FROM plate_manifest_exports WHERE manifest_id='${damagedId}';
    SELECT count(*) FROM plate_return_receipts WHERE manifest_id='${fixture.manifest.id}';
    ROLLBACK;`)).toBe('0\n0\n3')
  await page.reload()
  await page.getByLabel('Search plates').fill('Bulk pilot plate')
  await page.getByRole('button', { name: 'Open Wells', exact: true }).click()
  await page.getByRole('button', { name: 'Submission Manifests', exact: true }).click()
  await region.getByRole('button', { name: /Open Manifest.*· 1 wells/ }).click()
  await expect(region.getByRole('alert')).toBeVisible()
  await expect(region.getByRole('region', { name: 'Returned identities' })).toHaveCount(0)
  await region.screenshot({ path: info.outputPath('inconsistent-manifest-rejected.png'), animations: 'disabled' })

  const returnSha = createHash('sha256').update(returned.csv).digest('hex')
  const incorrectAccession = randomUUID()
  const originalManifest = `${manifests}/${fixture.manifest.id}`
  const returns = `${originalManifest}/reconciliations`
  const reportState = () => database(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    SELECT source_sha256, report, actor, recorded_at FROM plate_return_receipts
    WHERE manifest_id='${fixture.manifest.id}' ORDER BY source_sha256; ROLLBACK;`)
  // Model an inconsistent receipt on an intact manifest without changing a saved return.
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    INSERT INTO plate_return_receipts (tenant_id, plate_id, manifest_id, source_sha256, report, actor)
    SELECT tenant_id, plate_id, manifest_id, '${returnSha}', report || jsonb_build_object(
      'matched', 1, 'unresolved_wells', jsonb_build_array('A2') || (report->'unresolved_wells'),
      'rows', jsonb_build_array(jsonb_set(report#>'{rows,0}', '{accession_id}', to_jsonb('${incorrectAccession}'::text)))
    ), actor FROM plate_return_receipts WHERE manifest_id='${fixture.manifest.id}'
    AND source_sha256='${fixture.manifest.returnSha256}' RETURNING source_sha256; COMMIT;`)).toBe(returnSha)
  const before = reportState()
  expect((await request.get(originalManifest, { headers: reviewer })).status()).toBe(200)
  expect((await request.get(`${returns}/${fixture.manifest.returnSha256}`, { headers: reviewer })).status()).toBe(200)
  const invalidDetail = await request.get(`${returns}/${returnSha}`, { headers: reviewer })
  expect(invalidDetail.status()).toBe(500)
  expect(await invalidDetail.text()).not.toContain(incorrectAccession)
  expect((await request.post(returns, { headers: reviewer, data: returned })).status()).toBe(500)
  expect((await request.get(`${originalManifest}/reconciliation-coverage`, { headers: reviewer })).status()).toBe(500)
  expect((await request.get(`${returns}/${returnSha}`, { headers: outsider })).status()).toBe(404)
  expect((await request.post(returns, { headers: outsider, data: returned })).status()).toBe(404)
  expect(reportState()).toBe(before)

  await region.getByRole('button', { name: /Open Manifest.*· 12 wells/ }).click()
  const receiptDetail = page.waitForResponse(response => new URL(response.url()).pathname === `${returns}/${returnSha}`)
  await returnPanel.getByRole('button', { name: /Open Saved Return.*· 1 matched/ }).click()
  expect((await receiptDetail).status()).toBe(500)
  await expect(returnPanel.getByRole('alert')).toBeVisible()
  await expect(returnPanel.getByRole('table', { name: 'Returned Sample Check' })).toHaveCount(0)
  await returnPanel.screenshot({ path: info.outputPath('inconsistent-saved-return-rejected.png'), animations: 'disabled' })
})

test('can register a plate and enforce its organization boundary', async ({ page, request, baseURL }, info) => {
  expect(database('SELECT NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname=current_user;')).toBe('t')
  const suffix = randomUUID()
  const recorder = `recorder-${suffix}@example.test`
  const colleague = `colleague-${suffix}@example.test`
  const outsider = `outside-${suffix}@example.test`
  const password = randomUUID()
  const tenant = randomUUID()
  const org = randomUUID()
  const foreignTenant = randomUUID()
  const foreignOrg = randomUUID()
  const name = 'Pilot Plate GT-001'
  const barcode = `000${suffix.slice(0, 8)}`
  for (const email of [recorder, colleague, outsider]) {
    expect((await request.post('/api/auth/register', { data: { email, name: email.split('@')[0], password } })).ok()).toBeTruthy()
  }
  database(`BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${org}', 'Plate pilot ${suffix}', 'local', '${org}', '${tenant}', 'active'),
           ('${foreignOrg}', 'Outside organization ${suffix}', 'local', '${foreignOrg}', '${foreignTenant}', 'active');
    INSERT INTO memberships (id,user_id,organization_id,role,status)
    SELECT gen_random_uuid(), id, '${org}', 'member', 'active' FROM users WHERE email IN ('${recorder}', '${colleague}');
    INSERT INTO memberships (id,user_id,organization_id,role,status)
    SELECT gen_random_uuid(), id, '${foreignOrg}', 'member', 'active' FROM users WHERE email='${outsider}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, 'genotyping.read' FROM memberships WHERE organization_id IN ('${org}', '${foreignOrg}');
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'genotyping.write' FROM memberships m JOIN users u ON u.id=m.user_id
    WHERE m.organization_id IN ('${org}', '${foreignOrg}') AND u.email IN ('${colleague}', '${outsider}');
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT id, 'germplasm:accession:read' FROM memberships WHERE organization_id = '${org}';
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'germplasm:accession:write' FROM memberships m JOIN users u ON u.id=m.user_id
    WHERE m.organization_id='${org}' AND u.email='${recorder}';
    COMMIT;`)
  await signIn(page, recorder, password)
  await page.goto('/plates')
  await page.getByRole('button', { name: 'New Plate', exact: true }).click()
  const form = page.getByRole('dialog', { name: 'Register Plate' })
  await form.getByLabel('Plate Name').fill(name)
  await form.getByLabel('Barcode').fill(barcode)
  await form.screenshot({ path: info.outputPath('01-register-plate.png') })
  const created = page.waitForResponse(response => new URL(response.url()).pathname === rest && response.request().method() === 'POST')
  await form.getByRole('button', { name: 'Create Plate', exact: true }).click()
  const response = await created
  expect(response.status()).toBe(200)
  const saved = await response.json()
  expect(saved).toMatchObject({ name, plate_barcode: barcode, tenant_id: tenant, plate_format: 'PLATE_96',
    sample_type: 'DNA', registered_by: { email: recorder, issuer: 'local' } })
  expect(saved.registered_at_ms).toBeGreaterThan(0)
  await expect(page.getByText('Plate registered.')).toBeVisible()
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  await expect(page.getByText(barcode, { exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath('02-registered-plate.png'), animations: 'disabled' })

  const ownerHeaders = await credentials(request, recorder, password)
  const colleagueHeaders = await credentials(request, colleague, password)
  const outsiderHeaders = await credentials(request, outsider, password)
  expect(await (await request.get('/api/auth/me', { headers: outsiderHeaders })).json()).toMatchObject({ tenant_id: foreignTenant })
  const body = response.request().postDataJSON()
  expect(await (await request.post(rest, { headers: ownerHeaders, data: body })).json()).toMatchObject({ id: saved.id })
  expect((await request.post(rest, { headers: ownerHeaders, data: { ...body, request_id: randomUUID() } })).status()).toBe(409)
  const lookup = await request.get(`${brapi}/${saved.id}`, { headers: colleagueHeaders })
  expect(lookup.status()).toBe(200)
  expect((await lookup.json()).result).toMatchObject({
    plateDbId: saved.id, plateName: name, plateBarcode: barcode, plateFormat: 'PLATE_96', sampleType: 'DNA',
  })
  const list = await request.get(brapi, { headers: colleagueHeaders, params: { plateName: name, page: 0, pageSize: 1 } })
  expect((await list.json()).result.data).toMatchObject([{ plateDbId: saved.id }])
  expect((await request.get(`${rest}/${saved.id}`, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.get(`${brapi}/${saved.id}`, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await (await request.get(brapi, { headers: outsiderHeaders })).json()).result.data).toEqual([])
  expect(await (await request.get(rest, { headers: outsiderHeaders })).json()).toEqual([])
  expect((await request.get(`${brapi}/${saved.id}`)).status()).toBe(401)
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*), max(name), max(plate_barcode), max(registered_by->>'email') FROM plates WHERE id='${saved.id}';
    ROLLBACK;`)).toBe(`1|${name}|${barcode}|${recorder}`)
  expect(database(`SELECT count(*) FROM plates WHERE id='${saved.id}';`)).toBe('0')

  const accessionNumber = `WELL-${suffix}`
  const accessionResponse = await request.post('/api/v2/seed-bank/accessions', { headers: ownerHeaders, data: {
    number: accessionNumber, name: 'Synthetic Seed Bank accession',
  } })
  expect(accessionResponse.status()).toBe(200)
  const accession = await accessionResponse.json()
  const sampleName = 'Pilot Sample B3'
  const samplePath = '/api/v2/genotyping/samples'
  await page.goto('/samples/new')
  await page.getByLabel('Sample Name').fill(sampleName)
  await page.getByLabel('Search Seed Bank Accessions').fill(accessionNumber)
  await page.getByLabel('Accession', { exact: true }).selectOption(accession.id)
  const sampleSave = page.waitForResponse(r => new URL(r.url()).pathname === samplePath && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Create Sample' }).click()
  const sampleResponse = await sampleSave
  expect(sampleResponse.status()).toBe(200)
  const sample = await sampleResponse.json()
  expect(sample).toMatchObject({ name: sampleName, germplasm_id: accession.id })
  await expect(page.getByRole('link', { name: new RegExp(accessionNumber) })).toBeVisible()

  const wells = `${rest}/${saved.id}/wells`
  await page.goto('/plates')
  await page.getByRole('button', { name: 'Open Wells', exact: true }).click()
  const grid = page.getByRole('dialog', { name: `${name} Wells` })
  await grid.getByRole('button', { name: 'Well B3 empty', exact: true }).click()
  await grid.getByLabel('Accession-linked Sample').selectOption(sample.id)
  const assigned = page.waitForResponse(r => new URL(r.url()).pathname === wells && r.request().method() === 'POST')
  await grid.getByRole('button', { name: 'Assign Sample', exact: true }).click()
  const assignment = await assigned
  expect(assignment.status()).toBe(200)
  expect(await assignment.json()).toMatchObject({
    well: 'B3', revision: 0, sample_id: sample.id, accession_id: accession.id, assigned_by: { email: recorder },
  })
  const detail = grid.getByRole('region', { name: 'Details for well B3' })
  await expect(detail.getByRole('link', { name: sampleName })).toHaveAttribute('href', `/samples/${sample.id}`)
  await expect(detail.getByRole('link', { name: new RegExp(accessionNumber) })).toHaveAttribute('href', `/seed-bank/accessions/${accession.id}`)
  await expect(detail.getByText(recorder, { exact: true })).toBeVisible()
  await grid.screenshot({ path: info.outputPath('04-assigned-plate-well.png'), animations: 'disabled' })

  const placement = assignment.request().postDataJSON()
  expect((await request.post(wells, { headers: ownerHeaders, data: { ...placement, well: 'b03' } })).status()).toBe(200)
  expect((await request.post(wells, { headers: ownerHeaders, data: { ...placement, well: 'A13' } })).status()).toBe(400)
  expect((await request.post(wells, { headers: ownerHeaders, data: { ...placement, well: 'B4' } })).status()).toBe(409)
  const replacement = await request.post(samplePath, { headers: ownerHeaders, data: { name: 'Alternative sample', germplasm_id: accession.id } })
  expect(replacement.status()).toBe(200)
  expect((await request.post(wells, { headers: ownerHeaders, data: {
    ...placement, sample_id: (await replacement.json()).id, request_id: randomUUID(),
  } })).status()).toBe(409)
  const unlinked = await request.post(samplePath, { headers: ownerHeaders, data: { name: 'Unlinked sample' } })
  expect(unlinked.status()).toBe(200)
  expect((await request.post(wells, { headers: ownerHeaders, data: {
    well: 'B4', sample_id: (await unlinked.json()).id, request_id: randomUUID(),
  } })).status()).toBe(400)
  const foreign = await request.post(samplePath, { headers: outsiderHeaders, data: { name: 'Foreign sample' } })
  expect(foreign.status()).toBe(200)
  const foreignId = (await foreign.json()).id
  expect((await request.post(wells, { headers: ownerHeaders, data: {
    well: 'B4', sample_id: foreignId, request_id: randomUUID(),
  } })).status()).toBe(404)
  expect((await request.post(wells, { headers: outsiderHeaders, data: {
    well: 'B4', sample_id: foreignId, request_id: randomUUID(),
  } })).status()).toBe(404)
  expect((await request.get(wells, { headers: outsiderHeaders })).status()).toBe(404)
  expect(await (await request.get(wells, { headers: colleagueHeaders })).json())
    .toMatchObject([{ well: 'B3', sample_id: sample.id, accession_id: accession.id }])

  const replacementNumber = `CORRECTED-${suffix}`
  const replacementName = 'Corrected Pilot Sample B3'
  const reason = 'Bench sheet confirms the replacement sample was scanned into B3.'
  const replacementAccessionResponse = await request.post('/api/v2/seed-bank/accessions', {
    headers: ownerHeaders, data: { number: replacementNumber, name: 'Replacement Seed Bank accession' },
  })
  expect(replacementAccessionResponse.status()).toBe(200)
  const replacementAccession = await replacementAccessionResponse.json()
  const replacementSampleResponse = await request.post(samplePath, {
    headers: ownerHeaders, data: { name: replacementName, germplasm_id: replacementAccession.id },
  })
  expect(replacementSampleResponse.status()).toBe(200)
  const replacementSample = await replacementSampleResponse.json()
  const revisions = `${wells}/B3/revisions`
  const correction = { expected_revision: 0, sample_id: replacementSample.id, reason, request_id: randomUUID() }
  expect((await request.post(revisions, { headers: ownerHeaders, data: correction })).status()).toBe(403)
  expect((await request.get(revisions)).status()).toBe(401)
  expect((await request.get(revisions, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.post(revisions, { headers: outsiderHeaders, data: { ...correction, sample_id: foreignId } })).status()).toBe(404)
  expect((await request.post(revisions, { headers: colleagueHeaders, data: { ...correction, sample_id: foreignId } })).status()).toBe(404)
  expect((await request.post(revisions, { headers: colleagueHeaders, data: { ...correction, reason: '   ' } })).status()).toBe(400)
  expect((await request.post(revisions, { headers: colleagueHeaders, data: { ...correction, sample_id: sample.id } })).status()).toBe(400)
  expect((await request.post(`${wells}/A1/revisions`, { headers: colleagueHeaders, data: correction })).status()).toBe(404)
  expect(await (await request.get(revisions, { headers: ownerHeaders })).json()).toMatchObject({
    original: { sample_id: sample.id, revision: 0 },
    corrections: [],
  })

  const editorContext = await page.context().browser()!.newContext({ baseURL })
  try {
    const editor = await editorContext.newPage()
    await signIn(editor, colleague, password)
    await editor.goto('/plates')
    await editor.getByRole('button', { name: 'Open Wells', exact: true }).click()
    const editorGrid = editor.getByRole('dialog', { name: `${name} Wells` })
    await editorGrid.getByRole('button', { name: 'Well B3 occupied', exact: true }).click()
    await editorGrid.getByRole('button', { name: 'Correct Assignment' }).click()
    await editorGrid.getByLabel('Replacement Sample').selectOption(replacementSample.id)
    await expect(editorGrid.getByRole('button', { name: 'Save Correction' })).toBeDisabled()
    await editorGrid.getByLabel('Correction Reason').fill(reason)
    const savedCorrection = editor.waitForResponse(r => new URL(r.url()).pathname === revisions && r.request().method() === 'POST')
    await editorGrid.getByRole('button', { name: 'Save Correction' }).click()
    const correctedResponse = await savedCorrection
    expect(correctedResponse.status()).toBe(200)
    const corrected = await correctedResponse.json()
    expect(corrected).toMatchObject({
      previous_sample_id: sample.id,
      previous_accession_id: accession.id,
      assignment: { sample_id: replacementSample.id, accession_id: replacementAccession.id,
        revision: 1, assigned_by: { email: colleague } },
      reason,
    })
    expect(corrected.assignment.assigned_at_ms).toBeGreaterThan(0)
    const history = editorGrid.getByRole('region', { name: 'Assignment History' })
    await expect(history.getByRole('heading', { name: 'Revision 1' })).toBeVisible()
    await expect(history.getByText(reason, { exact: false })).toBeVisible()
    await expect(history.getByRole('link', { name: new RegExp(replacementNumber) })).toBeVisible()
    await editorGrid.screenshot({ path: info.outputPath('06-corrected-plate-well.png'), animations: 'disabled' })
    const submittedCorrection = correctedResponse.request().postDataJSON()
    const replay = await request.post(revisions, { headers: colleagueHeaders, data: submittedCorrection })
    expect(replay.status()).toBe(200)
    expect(await replay.json()).toEqual(corrected)
    expect((await request.post(revisions, { headers: colleagueHeaders, data: { ...submittedCorrection, reason: 'Different reason' } })).status()).toBe(409)
    expect((await request.post(revisions, { headers: colleagueHeaders, data: correction })).status()).toBe(409)
    expect((await request.post(wells, { headers: ownerHeaders, data: placement })).status()).toBe(200)
  } finally {
    await editorContext.close()
  }
  expect(await (await request.get(wells, { headers: ownerHeaders })).json()).toMatchObject([
    { well: 'B3', sample_id: replacementSample.id, accession_id: replacementAccession.id, revision: 1 },
  ])
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*), max(well), max(assigned_by->>'email'), bool_and(assigned_at IS NOT NULL)
      FROM plate_well_assignments WHERE plate_id='${saved.id}';
    ROLLBACK;`)).toBe(`1|B3|${recorder}|t`)
  expect(database(`SELECT count(*) FROM plate_well_assignments WHERE plate_id='${saved.id}';`)).toBe('0')
  expect(database(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT revision, previous_sample_id, previous_accession_id, sample_id, accession_id,
           assigned_by->>'email', reason, assigned_at IS NOT NULL
    FROM plate_well_corrections WHERE plate_id='${saved.id}' AND well='B3';
    ROLLBACK;`)).toBe(`1|${sample.id}|${accession.id}|${replacementSample.id}|${replacementAccession.id}|${colleague}|${reason}|t`)
  expect(database(`SELECT count(*) FROM plate_well_corrections WHERE plate_id='${saved.id}';`)).toBe('0')
  expect(database(`SELECT NOT has_table_privilege(current_user, 'plate_well_corrections',
    'UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER');`)).toBe('t')

  expect((await request.post(wells, { headers: ownerHeaders, data: { ...placement, well: 'D4', request_id: randomUUID() } })).status()).toBe(200)
  const concurrent = await Promise.all([randomUUID(), randomUUID()].map(request_id =>
    request.post(`${wells}/D4/revisions`, { headers: colleagueHeaders, data: { ...correction, request_id } })))
  expect(concurrent.map(r => r.status()).sort()).toEqual([200, 409])
  expect((await request.post(`${wells}/D4/revisions`, { headers: colleagueHeaders, data: {
    ...correction, request_id: randomUUID(), expected_revision: 1, sample_id: sample.id,
  } })).status()).toBe(200)
  expect(await (await request.get(`${wells}/D4/revisions`, { headers: ownerHeaders })).json()).toMatchObject({
    original: { sample_id: sample.id },
    corrections: [
      { previous_sample_id: sample.id, assignment: { revision: 1, sample_id: replacementSample.id } },
      { previous_sample_id: replacementSample.id, assignment: { revision: 2, sample_id: sample.id } },
    ],
  })
  await writeFile(statePath(), JSON.stringify({ id: saved.id, name, barcode, colleague, recorder, password,
    sampleName, accessionNumber, replacementName, replacementNumber, reason }), { mode: 0o600 })
})

test('can read the plate after the API restart', async ({ page, request }, info) => {
  const { id, name, barcode, colleague, recorder, password, sampleName, accessionNumber, replacementName, replacementNumber, reason } =
    JSON.parse(await readFile(statePath(), 'utf8'))
  const headers = await credentials(request, colleague, password)
  expect(await (await request.get(`${rest}/${id}`, { headers })).json()).toMatchObject({
    id, name, plate_barcode: barcode, registered_by: { email: recorder },
  })
  await signIn(page, recorder, password)
  await page.goto('/plates')
  await page.getByLabel('Search plates', { exact: true }).fill(barcode.slice(0, -1))
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  await expect(page.getByText(barcode, { exact: true })).toBeVisible()
  await expect(page.getByText(recorder, { exact: true })).toBeVisible()
  await expect(page.locator('time')).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}T/)
  await page.screenshot({ path: info.outputPath('03-plate-after-restart.png'), animations: 'disabled' })
  await page.getByRole('button', { name: 'Open Wells', exact: true }).click()
  const grid = page.getByRole('dialog', { name: `${name} Wells` })
  await grid.getByRole('button', { name: 'Well B3 occupied', exact: true }).click()
  const detail = grid.getByRole('region', { name: 'Details for well B3' })
  await expect(detail.getByRole('link', { name: replacementName })).toBeVisible()
  await expect(detail.getByRole('link', { name: new RegExp(replacementNumber) })).toBeVisible()
  await expect(detail.getByRole('button', { name: 'Correct Assignment' })).toHaveCount(0)
  await expect(detail.locator('time')).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}T/)
  await detail.getByRole('button', { name: 'View History' }).click()
  const history = detail.getByRole('region', { name: 'Assignment History' })
  const revision = history.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Revision 1', exact: true }) })
  await expect(revision.getByText(colleague, { exact: false })).toBeVisible()
  await expect(revision.getByText(reason, { exact: false })).toBeVisible()
  await expect(revision.getByRole('link', { name: sampleName, exact: true })).toBeVisible()
  await expect(revision.getByRole('link', { name: new RegExp(accessionNumber) })).toBeVisible()
  await expect(revision.getByRole('link', { name: replacementName })).toBeVisible()
  await expect(revision.getByRole('link', { name: new RegExp(replacementNumber) })).toBeVisible()
  await expect(revision.locator('time')).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}T/)
  await history.screenshot({ path: info.outputPath('07-well-revision-after-restart.png'), animations: 'disabled' })
  await revision.getByRole('link', { name: replacementName }).click()
  await expect(page.getByRole('heading', { name: replacementName })).toBeVisible()
  await expect(page.getByRole('link', { name: new RegExp(replacementNumber) })).toBeVisible()
})
