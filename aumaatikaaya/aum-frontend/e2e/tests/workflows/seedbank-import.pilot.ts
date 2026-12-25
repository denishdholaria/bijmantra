import { createHash, randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { expect, test, type Page, type Request } from '@playwright/test'
import { checkReadReceipt, credentials, postgres, signIn } from '../../helpers/seedbank-fixture'

const accessions = '/api/v2/seed-bank/accessions'
const passportHeader = 'number,name,common_crop_name,germplasm_pui\n'
const expandedPassportHeader = 'number,name,common_crop_name,germplasm_pui,genus,species,country_of_origin_code,external_reference_source,external_reference_id\n'
const optionalPassport = {
  genus: 'Oryza', species: 'sativa', country_of_origin_code: 'IND',
  external_reference_source: 'fixture.catalog', external_reference_id: '000R',
}

function expectBrApiPassport(result: Record<string, unknown>, id: string, number: string, pui: string) {
  expect(result).toMatchObject({
    germplasmDbId: id, accessionNumber: number, commonCropName: 'Rice', germplasmPUI: pui,
  })
  expect(result).not.toHaveProperty('creation')
  expect(result).not.toHaveProperty('source_sha256')
  const optionalFields = {
    genus: 'Oryza', species: 'sativa', countryOfOriginCode: 'IND',
    externalReferences: [{ referenceSource: 'fixture.catalog', referenceId: '000R' }],
  }
  const projection = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS
  const allowed = projection?.split(',').map(field => field.trim()) ?? Object.keys(optionalFields)
  for (const [field, value] of Object.entries(optionalFields)) {
    if (allowed.includes(field)) expect(result[field], field).toEqual(value)
    else expect(result, field).not.toHaveProperty(field)
  }
}

type ImportReplay = { key: string; csv: string; receipt: { batch_id: string; imported: number } }
type PassportCreation = {
  batch_id: string
  mode: 'register' | 'enrich'
  actor_issuer: string
  actor_subject: string
  recorded_at: string
  source_sha256: string
}

interface RecoveryFixture {
  owner: string
  readOnly: string
  outsider: string
  otherTenant: string
  tenant: string
  accessionId: string
  first: string
  enrichedPui: string
  exportId: string
  readIds: string[]
  csvPath: string
  replay: ImportReplay
  basicReplay: ImportReplay
  passportCreation: PassportCreation
  unkeyedAccessionId: string
  stalePreviewNumbers: [string, string]
  batchExport: { batchId: string; receiptId: string; csvPath: string; accessionIds: string[] }
}

function recoverySnapshot({ tenant, accessionId, exportId, readIds, replay, basicReplay, stalePreviewNumbers, batchExport }: RecoveryFixture) {
  return JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT json_build_object(
      'lifecycle', (SELECT json_agg(to_jsonb(e) ORDER BY e.id)
                    FROM accession_lifecycle_events e WHERE e.accession_id='${accessionId}'),
      'two_column', (SELECT to_jsonb(b) FROM accession_csv_imports b WHERE b.id='${basicReplay.receipt.batch_id}'),
      'basic_accessions', (
        SELECT json_agg(json_build_object('id', a.id, 'number', a.number, 'name', a.name) ORDER BY original.ordinal)
        FROM accession_csv_imports b
        CROSS JOIN LATERAL unnest(b.accession_ids) WITH ORDINALITY AS original(id, ordinal)
        JOIN accessions a ON (a.tenant_id, a.id)=(b.tenant_id, original.id)
        WHERE b.id='${basicReplay.receipt.batch_id}'
      ),
      'passport_import', (SELECT to_jsonb(p) FROM accession_passport_imports p WHERE p.id='${replay.receipt.batch_id}'),
      'passport_export', (SELECT to_jsonb(e) FROM accession_passport_exports e WHERE e.id='${exportId}'),
      'batch_export', (SELECT to_jsonb(e) FROM accession_passport_exports e WHERE e.id='${batchExport.receiptId}'),
      'passport_reads', (SELECT json_agg(to_jsonb(r) ORDER BY r.id) FROM accession_passport_reads r
                         WHERE r.id = ANY(ARRAY['${readIds.join("','")}']::uuid[])),
      'passport', (SELECT to_jsonb(p) FROM accession_passports p WHERE p.accession_id='${accessionId}'),
      'stale_preview_accessions', (
        SELECT json_agg(json_build_object('id', id, 'number', number, 'name', name) ORDER BY number)
        FROM accessions WHERE number IN ('${stalePreviewNumbers[0]}', '${stalePreviewNumbers[1]}')
      ),
      'catalogue_count', (SELECT count(*) FROM accessions),
      'two_column_count', (SELECT count(*) FROM accession_csv_imports),
      'passport_import_count', (SELECT count(*) FROM accession_passport_imports)
    );
    ROLLBACK;`))
}

async function verifySourceCsv(page: Page, csv: string, screenshot: string) {
  const panel = page.getByRole('group', { name: 'Verify source CSV' })
  const file = panel.getByLabel('Original CSV file')
  await expect(file).toBeVisible()
  const select = (text: string) => file.setInputFiles({ name: 'company.csv', mimeType: 'text/csv', buffer: Buffer.from(text) })
  const uploads: string[] = []
  const observe = (request: Request) => {
    if (request.postDataBuffer()?.includes(Buffer.from('fixture.catalog,000R'))) uploads.push(new URL(request.url()).pathname)
  }
  page.on('request', observe)
  try {
    await select(csv)
    await expect(panel.getByRole('status')).toHaveText('Exact match for this import batch.')
    await panel.screenshot({ path: screenshot, animations: 'disabled' })
    for (const changed of [csv.replace('Rice', 'rice'), csv.replace(/^\uFEFF/, ''), csv.replaceAll('\r\n', '\n')]) {
      expect(changed).not.toBe(csv)
      await select(changed)
      await expect(panel.getByRole('alert')).toContainText('differs from the imported CSV')
      await expect(panel.getByText('Exact match for this import batch.')).toHaveCount(0)
    }
    await select(csv)
    await expect(panel.getByRole('status')).toHaveText('Exact match for this import batch.')
    expect(uploads).toEqual([])
  } finally {
    page.off('request', observe)
  }
}

async function compareImportPage(page: Page, ids: string[], tenant: string, actor: string, screenshot: string,
  savedOptionalFields: string[] = []) {
  const passport = process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1'
  const allowed = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS?.split(',') ?? savedOptionalFields
  const omissions = passport ? savedOptionalFields.filter(field => !allowed.includes(field))
    : ['commonCropName', 'germplasmPUI', ...savedOptionalFields]
  const panel = page.getByRole('region', { name: 'BrAPI page comparison' })
  await expect(panel).toBeVisible()
  await panel.getByRole('button', { name: 'Compare this page with BrAPI' }).click()
  await expect(panel.getByRole('status')).toContainText(`Checked ${ids.length} of ${ids.length} on this page`)
  const rows = panel.getByRole('listitem')
  await expect(rows).toHaveCount(ids.length)
  const receipts: string[] = []
  for (const [index, id] of ids.entries()) {
    const row = rows.nth(index)
    await expect(row).toContainText('Returned values match')
    await expect(row).toContainText(omissions.length ? 'Omitted by BrAPI — ' + omissions.join(', ') : 'No saved fields omitted')
    await row.locator('summary').click()
    await expect(row).toContainText(id)
    for (const [label, source] of [['Seed Bank', 'seed_bank_detail'], ['BrAPI', 'brapi_detail']]) {
      if (label === 'BrAPI' && !passport) {
        await expect(row).toContainText('Compatibility reads have no passport receipt.')
        continue
      }
      const value = await row.getByLabel(label + ' read receipt').innerText()
      receipts.push(checkReadReceipt(value, tenant, actor, source, [id]))
    }
  }
  expect(new Set(receipts).size).toBe(ids.length * (passport ? 2 : 1))
  await panel.screenshot({ path: screenshot, animations: 'disabled' })
  return receipts
}

async function compareSavedPassport(page: Page, id: string, tenant: string, actor: string, screenshot: string,
  alternate?: 'compatibility' | 'full') {
  const panel = page.getByRole('region', { name: 'BrAPI comparison' })
  const compare = panel.getByRole('button', { name: 'Compare with BrAPI' })
  await expect(compare).toBeVisible()
  if (!alternate) await expect(panel.getByRole('table')).toHaveCount(0)
  const waitForRead = (path: string) => page.waitForResponse(response =>
    response.request().method() === 'GET' && new URL(response.url()).pathname === path)
  const native = waitForRead(`${accessions}/${id}/passport`)
  const brapi = waitForRead(`/brapi/v2/germplasm/${id}`)
  await compare.click()
  const passport = alternate ? alternate === 'full' : process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1'
  await expect(panel.getByRole('status')).toContainText(passport ? 'Passport response' : 'Compatibility response')
  const nativeId = checkReadReceipt((await native).headers()['x-passport-read-id'], tenant, actor, 'seed_bank_detail', [id])
  const response = await brapi
  const brapiId = response.headers()['x-passport-read-id']
  if (!passport) {
    const { result } = await response.json()
    const { number } = await (await native).json()
    expect(result).toEqual({ germplasmDbId: id, accessionNumber: number,
      germplasmName: number, defaultDisplayName: 'Pilot, Alpha' })
  }
  await expect(panel).toContainText(nativeId)
  if (passport) {
    await expect(panel).toContainText(checkReadReceipt(brapiId, tenant, actor, 'brapi_detail', [id]))
  } else {
    expect(brapiId).toBeUndefined()
    await expect(panel).toContainText('No BrAPI passport receipt')
  }
  const row = (field: string) => panel.getByRole('row').filter({ has: page.getByRole('rowheader', { name: field, exact: true }) })
  await expect(row('germplasmDbId')).toContainText(id)
  await expect(row('defaultDisplayName')).toContainText('Pilot, Alpha')
  await expect(row('germplasmPUI')).toContainText(passport ? 'Matches' : 'Not returned')
  const fields = alternate ? undefined : process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS?.split(',').map(field => field.trim())
  for (const field of ['genus', 'species', 'countryOfOriginCode', 'externalReferences']) {
    await expect(row(field)).toContainText(passport && (!fields || fields.includes(field)) ? 'Matches' : 'Not returned')
  }
  await expect(row('externalReferences')).toContainText('000R')
  await expect(panel.getByText('Differs', { exact: true })).toHaveCount(0)
  // The app shell scrolls independently of the page. Capture the receipts too.
  const viewport = page.viewportSize()
  if (viewport) await page.setViewportSize({ ...viewport, height: 1280 })
  try {
    await panel.scrollIntoViewIfNeeded()
    await panel.screenshot({ path: screenshot, animations: 'disabled' })
  } finally {
    if (viewport) await page.setViewportSize(viewport)
  }
}

test('imports Seed Bank accessions atomically into PostgreSQL and scopes them to the tenant', async ({ page, request, browser, baseURL }, info) => {
  // The two-API run also verifies profile changes and captures both saved-passport projections.
  test.setTimeout(process.env.SEEDBANK_REVIEW_API ? 600_000 : 360_000)
  expect(postgres(`SELECT NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname=current_user;`)).toBe('t')
  const password = process.env.SEEDBANK_PILOT_TEST_PASSWORD ?? randomUUID()
  const prefix = `PILOT-${Date.now()}-${randomUUID().slice(0, 8)}`
  const tenant = randomUUID()
  const otherTenant = randomUUID()
  const organization = randomUUID()
  const otherOrganization = randomUUID()
  const owner = `seedbank-owner-${prefix.toLowerCase()}@example.test`
  const colleague = `seedbank-colleague-${prefix.toLowerCase()}@example.test`
  const readOnly = `seedbank-reader-${prefix.toLowerCase()}@example.test`
  const outsider = `seedbank-outsider-${prefix.toLowerCase()}@example.test`
  const writeOnly = `seedbank-write-only-${prefix.toLowerCase()}@example.test`
  const noAccess = `seedbank-no-access-${prefix.toLowerCase()}@example.test`
  const first = `${prefix}-001`
  const second = `${prefix}-002`
  const uncommitted = `${prefix}-000`
  const manual = `MANUAL-${prefix}`

  for (const email of [owner, colleague, readOnly, outsider, noAccess, writeOnly]) {
    const response = await request.post('/api/auth/register', { data: { email, password, name: 'Synthetic pilot user' } })
    expect(response.ok()).toBeTruthy()
  }
  postgres(`
    BEGIN;
    INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
    VALUES ('${organization}', 'Pilot seed bank', 'local', '${organization}', '${tenant}', 'active'),
           ('${otherOrganization}', 'Other pilot seed bank', 'local', '${otherOrganization}', '${otherTenant}', 'active');
    INSERT INTO memberships (id, user_id, organization_id, role, status)
    SELECT gen_random_uuid(), id, CASE WHEN email='${outsider}' THEN '${otherOrganization}'::uuid ELSE '${organization}'::uuid END,
           'member', 'active'
    FROM users WHERE email IN ('${owner}', '${colleague}', '${readOnly}', '${outsider}', '${noAccess}', '${writeOnly}');
    INSERT INTO membership_permissions (membership_id, permission)
    SELECT m.id, 'germplasm:accession:read'
    FROM memberships m JOIN users u ON u.id=m.user_id WHERE u.email IN ('${owner}', '${colleague}', '${readOnly}', '${outsider}')
    UNION ALL
    SELECT m.id, 'germplasm:accession:write'
    FROM memberships m JOIN users u ON u.id=m.user_id WHERE u.email IN ('${owner}', '${colleague}', '${outsider}', '${writeOnly}')
    UNION ALL
    SELECT m.id, 'compute:analysis:read'
    FROM memberships m JOIN users u ON u.id=m.user_id WHERE u.email='${noAccess}';
    COMMIT;
  `)

  const upload = (text: string | Buffer, headers: Record<string, string> = {}) => request.post(`${accessions}/import`, {
    headers: { 'Content-Type': 'text/csv', ...headers }, data: text,
  })
  expect((await upload(`number,name\n${first},Unauthorized\n`)).status()).toBe(401)
  const readerHeaders = await credentials(request, readOnly, password)
  expect((await upload(`number,name\n${first},Read only\n`, readerHeaders)).status()).toBe(403)
  const noAccessHeaders = await credentials(request, noAccess, password)
  expect((await request.get('/brapi/v2/germplasm', { headers: noAccessHeaders })).status()).toBe(403)
  const basicWriter = await credentials(request, owner, password)
  const invalidEncodingMessage = 'Save the file as CSV UTF-8 and try again.'
  const legacyBasic = await upload(Buffer.from(`number,name\r\n${first},Café\r\n`, 'latin1'), basicWriter)
  expect(legacyBasic.status()).toBe(400)
  expect(await legacyBasic.json()).toMatchObject({ message: expect.stringContaining(invalidEncodingMessage) })
  expect((await upload(Buffer.alloc(256 * 1024 + 1), basicWriter)).status()).toBe(413)

  await signIn(page, owner, password)
  await page.goto('/seed-bank/accessions')
  await page.getByRole('link', { name: 'Import CSV' }).click()

  async function uploadInBrowser(csv: string, path = `${accessions}/import`) {
    await page.getByLabel('Accession CSV').setInputFiles({ name: 'accessions.csv', mimeType: 'text/csv', buffer: Buffer.from(csv) })
    const response = page.waitForResponse(response => new URL(response.url()).pathname === path && response.request().method() === 'POST')
    await page.getByRole('button', { name: 'Import CSV' }).click()
    return response
  }

  expect((await uploadInBrowser(`number,name,species\n${first},Synthetic,N/A\n`)).status()).toBe(400)
  await expect(page.getByRole('alert')).toContainText('CSV header must be number,name')
  const truncatedNumber = `${prefix}-TRUNCATED`
  const truncated = await uploadInBrowser(`number,name\r\n${first},Valid first row\r\n${truncatedNumber},"Incomplete name`)
  expect(truncated.status()).toBe(400)
  await expect(page.getByRole('alert')).toContainText('CSV record 3 has an unclosed quoted field')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM accessions;
    SELECT count(*) FROM accession_csv_imports; ROLLBACK;`)).toBe('0\n0')
  await page.screenshot({ path: info.outputPath('invalid-accession-csv-quotes.png'), animations: 'disabled' })
  const basicCsv = `\uFEFFnumber,name\r\n${first},"Pilot, Alpha"\r\n${second},\r\n`
  let basicKey = ''
  let basicReceipt = { batch_id: '', imported: 0 }
  await page.route(url => url.pathname === `${accessions}/import`, async route => {
    basicKey = (await route.request().allHeaders())['idempotency-key'] ?? ''
    const attempts = await Promise.all([route.fetch(), upload(basicCsv, { ...basicWriter, 'Idempotency-Key': basicKey })])
    for (const attempt of attempts) expect(attempt.status(), await attempt.text()).toBe(201)
    basicReceipt = await attempts[0].json()
    expect(await attempts[1].json()).toEqual(basicReceipt)
    await route.abort('failed')
  }, { times: 1 })
  await page.getByLabel('Accession CSV').setInputFiles({ name: 'accessions.csv', mimeType: 'text/csv', buffer: Buffer.from(basicCsv) })
  await page.getByRole('button', { name: 'Import CSV' }).click()
  await expect(page.getByRole('alert')).toContainText('Retry the same CSV in this tab to recover the import receipt.')
  expect(basicKey).toMatch(/^[0-9a-f-]{36}$/)
  expect(basicReceipt).toMatchObject({ batch_id: expect.any(String), imported: 2 })
  await page.reload()
  const basicRetry = await uploadInBrowser(basicCsv)
  expect(basicRetry.status()).toBe(201)
  expect((await basicRetry.request().allHeaders())['idempotency-key']).toBe(basicKey)
  expect(await basicRetry.json()).toEqual(basicReceipt)
  await expect(page.getByRole('status')).toContainText('2 accessions imported.')
  await expect(page.getByRole('status')).toContainText(basicReceipt.batch_id)
  await page.getByRole('status').screenshot({ path: info.outputPath('recovered-accession-receipt.png'), animations: 'disabled' })
  for (const [csv, caller] of [
    [basicCsv, await credentials(request, colleague, password)],
    [basicCsv.replace('Pilot, Alpha', 'Changed'), basicWriter],
  ] as const) {
    const conflict = await upload(csv, { ...caller, 'Idempotency-Key': basicKey })
    expect(conflict.status()).toBe(409)
    expect(await conflict.json()).toEqual({ message: 'This import request identifier already belongs to a different submission' })
  }
  expect((await uploadInBrowser(`number,name\n${uncommitted},Rollback candidate\n${first},Duplicate\n`)).status()).toBe(409)
  await expect(page.getByRole('alert')).toContainText('already exists')
  await page.getByRole('link', { name: 'Back to Accessions' }).click()
  await page.getByLabel('Search by accession number or name').fill(prefix.toLowerCase())
  await page.getByRole('button', { name: 'Search', exact: true }).click()
  await expect(page.getByRole('link', { name: first, exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: second, exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: uncommitted, exact: true })).toHaveCount(0)
  await page.getByRole('link', { name: first, exact: true }).click()
  await expect(page.getByRole('heading', { name: first, exact: true })).toBeVisible()
  await page.reload()
  await expect(page.getByText('Pilot, Alpha', { exact: true })).toBeVisible()
  const accessionId = new URL(page.url()).pathname.split('/').at(-1)
  const ownerHeaders = await credentials(request, owner, password)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT id, accession_ids[1], cardinality(accession_ids), encode(source_sha256, 'hex'),
           actor_subject=(SELECT id::text FROM users WHERE email='${owner}'), recorded_at IS NOT NULL
      FROM accession_csv_imports WHERE request_id='${basicKey}';
    SELECT NOT has_table_privilege(current_user,'accession_csv_imports','UPDATE')
       AND NOT has_table_privilege(current_user,'accession_csv_imports','DELETE');
    SELECT count(*) FROM accession_csv_imports; ROLLBACK;`))
    .toBe(`${basicReceipt.batch_id}|${accessionId}|2|${createHash('sha256').update(basicCsv).digest('hex')}|t|t\nt\n1`)

  await page.getByRole('link', { name: 'Back to Accessions' }).click()
  await page.getByRole('link', { name: 'Register accession' }).click()
  await expect(page.getByRole('heading', { name: 'Register accession', exact: true })).toBeVisible()
  await page.getByLabel('Accession number').fill(manual)
  await page.getByLabel('Name (optional)').fill('Pilot manual entry')
  await expect(page.getByLabel('Accession number')).toHaveValue(manual)
  const registration = page.waitForResponse(response => new URL(response.url()).pathname === accessions && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Register accession' }).click()
  expect((await registration).ok()).toBeTruthy()
  await expect(page.getByRole('heading', { name: manual, exact: true })).toBeVisible()
  const manualId = new URL(page.url()).pathname.split('/').at(-1)

  const enrichedPui = `urn:uuid:${randomUUID()}`
  await page.getByRole('link', { name: 'Back to Accessions' }).click()
  await page.getByRole('link', { name: 'Import CSV' }).click()
  await page.getByLabel('Import mode').selectOption('enrich')
  const template = page.waitForEvent('download')
  await page.getByRole('link', { name: 'Download CSV template' }).click()
  const templateFile = info.outputPath('accession-passports-template.csv')
  await (await template).saveAs(templateFile)
  expect(await readFile(templateFile, 'utf8')).toBe(expandedPassportHeader)
  const previewPath = `${accessions}/passports/preview`
  const validEnrichment = `\uFEFF${expandedPassportHeader.trimEnd()}\r\n${first},,Rice,${enrichedPui},Oryza,sativa,ind,fixture.catalog,000R\r\n`
  const previewHeaders = { ...ownerHeaders, 'Content-Type': 'text/csv' }
  const malformedPassport = 'number,name,common_crop_name,germplasm_pui\n' +
    `${prefix}-BAD-A,,Rice,https://example.test/material/${prefix}-A\n` +
    `${prefix}-BAD-B,,Rice,"https://example.test/material/${prefix}-B`
  const malformedRequest = randomUUID()
  for (const action of ['preview', 'import']) {
    const response = await request.post(`${accessions}/passports/${action}`, {
      params: { mode: 'register' }, headers: { ...previewHeaders, 'Idempotency-Key': malformedRequest },
      data: malformedPassport,
    })
    expect(response.status(), action).toBe(400)
    expect(await response.json()).toEqual({ message: 'CSV record 3 has an unclosed quoted field' })
  }
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM accessions WHERE number IN ('${prefix}-BAD-A', '${prefix}-BAD-B');
    SELECT count(*) FROM accession_passports;
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0\n0')
  const preview = await request.post(previewPath, { params: { mode: 'enrich' }, headers: previewHeaders, data: validEnrichment })
  expect(preview.status()).toBe(200)
  expect(await preview.json()).toEqual({ valid: 1 })
  const targetParams = { mode: 'enrich', include_records: true, include_visibility: true, include_targets: true }
  const limited = await request.post(previewPath, {
    params: targetParams, headers: { ...await credentials(request, writeOnly, password), 'Content-Type': 'text/csv' },
    data: validEnrichment,
  })
  expect(limited.status()).toBe(200)
  const limitedBody = await limited.json()
  expect(limitedBody.targets).toBeNull()
  expect(JSON.stringify(limitedBody)).not.toContain('Pilot, Alpha')
  expect(JSON.stringify(limitedBody)).not.toContain(accessionId)
  // File order differs from both accession number and creation order.
  const multiple = await request.post(previewPath, {
    params: targetParams, headers: previewHeaders,
    data: passportHeader + `${second},,Rice,urn:uuid:${randomUUID()}\n${first},,Rice,${enrichedPui}\n`,
  })
  expect(multiple.status()).toBe(200)
  expect((await multiple.json()).targets).toEqual([
    { record: 2, number: second, accession_id: expect.any(String), name: null, lifecycle_status: 'active' },
    { record: 3, number: first, accession_id: accessionId, name: 'Pilot, Alpha', lifecycle_status: 'active' },
  ])
  expect((await request.post(previewPath, { params: { mode: 'enrich', include_records: true },
    headers: { ...readerHeaders, 'Content-Type': 'text/csv' }, data: validEnrichment })).status()).toBe(403)
  expect((await request.post(previewPath, { params: { mode: 'enrich' }, data: validEnrichment })).status()).toBe(401)
  const anotherOrganization = await credentials(request, outsider, password)
  expect((await request.post(previewPath, { params: targetParams,
    headers: { ...anotherOrganization, 'Content-Type': 'text/csv' }, data: validEnrichment })).status()).toBe(409)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accession_passports WHERE accession_id='${accessionId}';
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0')
  const invalidOrigin = await uploadInBrowser(
    `${expandedPassportHeader}${first},,Rice,${enrichedPui},Oryza,sativa,ZZZ,fixture.catalog,000R\n`,
    `${accessions}/passports/import`,
  )
  expect(invalidOrigin.status()).toBe(400)
  await expect(page.getByRole('alert')).toContainText('CSV record 2 country_of_origin_code')
  const passportImport = `${accessions}/passports/import`
  const invalidPassportRows = expandedPassportHeader +
    `${first},,Rice,${enrichedPui},Oryza,sativa,ZZZ,,\n` +
    `${first},,Rice,${enrichedPui},Oryza,sativa,IND,,\n` +
    `${second},,Rice,invalid-pui,Oryza,sativa,IND,,\n` +
    `${manual},,Rice\n`
  const rowMessages = [
    'CSV record 2 country_of_origin_code must be a current ISO 3166-1 alpha-3 code',
    'CSV record 4 requires a germplasm_pui using HTTPS or urn:uuid',
    'CSV record 5 must have 9 fields',
  ]
  const firstError = await request.post(previewPath, {
    params: { mode: 'enrich' }, headers: previewHeaders, data: invalidPassportRows,
  })
  expect(firstError.status()).toBe(400)
  expect(await firstError.json()).toEqual({ message: rowMessages[0] })
  const invalidCommit = await request.post(passportImport, {
    params: { mode: 'enrich', include_errors: true }, headers: previewHeaders, data: invalidPassportRows,
  })
  expect(invalidCommit.status()).toBe(400)
  expect(await invalidCommit.json()).toEqual({ message: rowMessages[0] })
  await page.getByLabel('Accession CSV').setInputFiles({
    name: 'invalid-passports.csv', mimeType: 'text/csv', buffer: Buffer.from(invalidPassportRows),
  })
  const invalidPreview = page.waitForResponse(response => new URL(response.url()).pathname === previewPath)
  await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
  const failedPreview = await invalidPreview
  expect(failedPreview.status()).toBe(400)
  expect(failedPreview.headers()['cache-control']).toBe('no-store')
  expect(await failedPreview.json()).toEqual({
    message: rowMessages[0],
    errors: rowMessages.map(message => ({ message })),
  })
  const previewAlert = page.getByRole('alert')
  await expect(page.getByRole('button', { name: 'Import CSV', exact: true })).toBeDisabled()
  await expect(previewAlert.getByRole('listitem')).toHaveText(rowMessages)
  await expect(page.getByRole('region', { name: 'Review validated records' })).toHaveCount(0)
  await previewAlert.screenshot({ path: info.outputPath('passport-csv-row-errors.png'), animations: 'disabled' })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM accession_passports;
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0')
  await page.getByLabel('Accession CSV').setInputFiles({
    name: 'legacy-encoding.csv', mimeType: 'text/csv',
    buffer: Buffer.from(validEnrichment.slice(1).replace(',Rice,', ',Café,'), 'latin1'),
  })
  for (const [path, button] of [[passportImport, 'Import CSV'], [previewPath, 'Check CSV']]) {
    const rejected = page.waitForResponse(response => new URL(response.url()).pathname === path)
    await page.getByRole('button', { name: button, exact: true }).click()
    expect((await rejected).status()).toBe(400)
    await expect(page.getByRole('alert')).toContainText(invalidEncodingMessage)
  }
  await page.screenshot({ path: info.outputPath('accession-csv-encoding-error.png'), animations: 'disabled' })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM accession_passports;
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0')
  await page.getByLabel('Accession CSV').setInputFiles({
    name: 'enrichment.csv', mimeType: 'text/csv', buffer: Buffer.from(validEnrichment),
  })
  // A valid CSV must stay on the reviewed path even if the check response is lost or incomplete.
  const checkButton = page.getByRole('button', { name: 'Check CSV', exact: true })
  const importButton = page.getByRole('button', { name: 'Import CSV', exact: true })
  const importForm = page.locator('form').filter({ has: page.getByLabel('Accession CSV') })
  const writes: string[] = []
  const trackWrite = (request: Request) => {
    const path = new URL(request.url()).pathname
    if (request.method() === 'POST' && path.startsWith(passportImport)) writes.push(path)
  }
  page.on('request', trackWrite)
  for (const fault of ['lost', 'incomplete']) {
    await page.route(url => url.pathname === previewPath, async route => {
      const result = await route.fetch()
      expect(result.status()).toBe(200)
      if (fault === 'lost') return route.abort('failed')
      await route.fulfill({ response: result, json: { ...await result.json(), records: [] } })
    }, { times: 1 })
    await checkButton.click()
    await expect(importForm.getByRole('alert')).toContainText('Run Check CSV again')
    await expect(importButton).toBeDisabled()
    await expect(importForm.getByRole('status')).toHaveCount(0)
    await expect(importForm.getByRole('region', { name: 'Review validated records' })).toHaveCount(0)
    await importForm.evaluate((form: HTMLFormElement) => form.requestSubmit())
    await importForm.screenshot({ path: info.outputPath('passport-review-' + fault + '.png'), animations: 'disabled' })
  }
  const checked = page.waitForResponse(response => new URL(response.url()).pathname === previewPath)
  await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
  const checkedResponse = await checked
  page.off('request', trackWrite)
  expect(writes).toEqual([])
  expect(checkedResponse.status()).toBe(200)
  expect(checkedResponse.headers()['cache-control']).toBe('no-store')
  await expect(page.getByRole('status')).toHaveText('1 passport is ready to import.')
  const passportEnabled = process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1'
  const fields = ['genus', 'species', 'countryOfOriginCode', 'externalReferences']
  const allowedFields = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS?.split(',').map(s => s.trim()) ?? fields
  const visibility = {
    profile: passportEnabled ? 'passport' : 'compatibility',
    optional_fields: passportEnabled ? fields.filter(field => allowedFields.includes(field)) : [],
    source_sha256: createHash('sha256').update(validEnrichment).digest('hex'),
  }
  const checkedPreview = await checkedResponse.json()
  expect(checkedPreview.visibility).toEqual(visibility)
  expect(checkedPreview.targets).toEqual([{
    record: 2, number: first, accession_id: accessionId, name: 'Pilot, Alpha', lifecycle_status: 'active',
  }])
  const reviewHash = checkedPreview.review_sha256
  expect(reviewHash).toMatch(/^[a-f0-9]{64}$/)
  const sharing = page.getByRole('region', { name: 'BrAPI field review' })
  await expect(sharing).toContainText(visibility.source_sha256)
  await expect(sharing).toContainText(passportEnabled ? 'Passport profile' : 'Compatibility profile')
  await expect(sharing).toContainText('fixture.catalog (1)')
  for (const field of fields) {
    await expect(sharing.getByRole('row').filter({ hasText: field })).toContainText(
      visibility.optional_fields.includes(field) ? 'Visible' : 'Withheld',
    )
  }
  await expect(sharing.getByRole('row').filter({ hasText: 'germplasmPUI' })).toContainText(passportEnabled ? 'Visible' : 'Withheld')
  await expect(sharing.getByRole('row').filter({ hasText: 'defaultDisplayName' })).toContainText('Visible')
  await expect(sharing.getByRole('row').filter({ hasText: 'accessionNumber' })).toContainText('Visible')
  await sharing.screenshot({ path: info.outputPath('brapi-field-review.png') })
  const review = page.getByRole('region', { name: 'Review validated records', exact: true })
  await expect(review.getByText('IND', { exact: true })).toBeVisible()
  await expect(review.getByText('000R', { exact: true })).toBeVisible()
  await expect(review.getByText(enrichedPui, { exact: true })).toBeVisible()
  await expect(review.getByText(accessionId!, { exact: true })).toBeVisible()
  await expect(review.getByText('Pilot, Alpha', { exact: true })).toBeVisible()
  await expect(review.getByText('Active', { exact: true })).toBeVisible()
  await review.screenshot({ path: info.outputPath('passport-enrichment-target.png'), animations: 'disabled' })
  await page.screenshot({ path: info.outputPath('accession-passport-preview.png'), animations: 'disabled' })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0')
  const reviewApi = process.env.SEEDBANK_REVIEW_API
  const reviewedPath = passportImport + '/reviewed'
  const reviewHeaders = { ...previewHeaders, 'X-Passport-Review': reviewHash, 'Idempotency-Key': randomUUID() }
  const lifecyclePath = `/api/v2/germplasm/accessions/${accessionId}`
  const editor = await credentials(request, colleague, password)
  const retiredBy = postgres(`SELECT id FROM users WHERE email='${colleague}'`)
  const restoredBy = postgres(`SELECT id FROM users WHERE email='${owner}'`)
  expect(retiredBy).not.toBe(restoredBy)
  const retire = await request.post(lifecyclePath + '/retire', {
    headers: editor, data: { actor_id: restoredBy, reason: 'other', note: 'Synthetic retirement after passport review' },
  })
  expect(retire.status()).toBe(200)
  expect((await retire.json()).retired_by).toBe(retiredBy)
  const retiredSubmission = page.waitForResponse(response => new URL(response.url()).pathname === reviewedPath)
  await importButton.click()
  expect((await retiredSubmission).status()).toBe(409)
  await expect(importForm.getByRole('alert')).toContainText('Run Check CSV again')
  await expect(importButton).toBeDisabled()
  await expect(review).toHaveCount(0)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT lifecycle_status FROM accessions WHERE id='${accessionId}';
    SELECT count(*) FROM accession_passports;
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('retired\n0\n0')
  await checkButton.click()
  await expect(review.getByText('Retired', { exact: true })).toBeVisible()
  await expect(review).toContainText('Retired accessions in this file: 1')
  await review.getByRole('button', { name: 'Show status history' }).click()
  const retirement = review.getByRole('list', { name: 'Status history, newest first' })
  await expect(retirement.getByText(retiredBy, { exact: true })).toBeVisible()
  await expect(retirement).toContainText('Synthetic retirement after passport review')
  await expect(retirement.locator('time')).toHaveAttribute('datetime', /Z$/)
  await review.screenshot({ path: info.outputPath('passport-review-retired.png'), animations: 'disabled' })
  const reason = 'Synthetic accession returned to active status'
  expect((await request.post(lifecyclePath + '/restore', {
    headers: readerHeaders, data: { reason },
  })).status()).toBe(403)
  expect((await request.post(lifecyclePath + '/restore', {
    headers: ownerHeaders, data: { reason: ' ' },
  })).status()).toBe(400)
  const restore = await request.post(lifecyclePath + '/restore', {
    headers: ownerHeaders, data: { reason, actor_id: retiredBy },
  })
  expect(restore.status()).toBe(200)
  expect((await restore.json()).retired_by).toBeNull()
  const historyPath = lifecyclePath + '/lifecycle-events'
  const history = await request.get(historyPath, { headers: readerHeaders })
  expect(history.status()).toBe(200)
  expect(await history.json()).toMatchObject([
    { event_type: 'retired', actor_id: retiredBy, reason: 'other', note: 'Synthetic retirement after passport review', occurred_at: expect.any(String) },
    { event_type: 'restored', actor_id: restoredBy, reason, occurred_at: expect.any(String) },
  ])
  const foreignHistory = await request.get(historyPath, { headers: anotherOrganization })
  expect(foreignHistory.status()).toBe(200)
  expect(await foreignHistory.json()).toEqual([])
  await checkButton.click()
  await expect(review.getByText('Active', { exact: true })).toBeVisible()
  for (const [headers, expected] of [[previewHeaders, 400], [{ ...previewHeaders, 'X-Passport-Review': reviewHash }, 400],
    [{ ...reviewHeaders, 'X-Passport-Review': 'invalid' }, 400],
    [{ ...reviewHeaders, ...await credentials(request, colleague, password) }, 409]] as const) {
    expect((await request.post(reviewedPath, {
      params: { mode: 'enrich' }, headers, data: validEnrichment,
    })).status()).toBe(expected)
  }
  for (const [mode, data] of [['register', validEnrichment], ['enrich', validEnrichment.replace('Rice', 'rice')]]) {
    const rejected = await request.post(reviewedPath, { params: { mode }, headers: reviewHeaders, data })
    expect(rejected.status()).toBe(409)
    expect((await rejected.json()).message).toContain('Run Check CSV again')
  }
  expect((await request.post(passportImport, {
    params: { mode: 'enrich' }, headers: reviewHeaders, data: validEnrichment,
  })).status()).toBe(400)
  if (reviewApi) {
    if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(reviewApi)) throw new Error('Review API must use fixture loopback')
    const alternate = await request.post(reviewApi + previewPath, {
      params: targetParams, headers: previewHeaders, data: validEnrichment,
    })
    expect(alternate.status()).toBe(200)
    const changedReview = await alternate.json()
    const broadened = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS === 'genus,countryOfOriginCode'
    expect(changedReview.visibility).toEqual({
      profile: broadened ? 'passport' : 'compatibility',
      optional_fields: broadened ? fields : [],
      source_sha256: visibility.source_sha256,
    })
    expect(changedReview.review_sha256).not.toEqual(reviewHash)
    // Route the actual browser submission to a second API with different BrAPI settings.
    const submit = (url: URL) => [passportImport, reviewedPath].includes(url.pathname)
    await page.route(submit, async route => {
      const url = new URL(route.request().url())
      const response = await route.fetch({ url: reviewApi + url.pathname + url.search })
      await route.fulfill({ response })
    }, { times: 1 })
    const changed = page.waitForResponse(r => submit(new URL(r.url())))
    await page.getByRole('button', { name: 'Import CSV' }).click()
    expect((await changed).status()).toBe(409)
    await expect(page.getByRole('alert')).toContainText('Run Check CSV again')
    await expect(page.getByRole('button', { name: 'Import CSV' })).toBeDisabled()
    expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
      SELECT count(*) FROM accession_passports;
      SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0')
    await page.getByRole('alert').screenshot({ path: info.outputPath('changed-passport-review.png') })
    await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
    await expect(sharing).toContainText(visibility.source_sha256)
  }
  let lostKey = ''
  let lostReceipt = { batch_id: '', imported: 0 }
  await page.route(url => url.pathname === reviewedPath && url.searchParams.get('mode') === 'enrich', async route => {
    expect(await route.request().headerValue('x-passport-review')).toBe(reviewHash)
    lostKey = (await route.request().allHeaders())['idempotency-key'] ?? ''
    const committed = await route.fetch()
    expect(committed.status(), await committed.text()).toBe(201)
    lostReceipt = await committed.json()
    await route.abort('failed')
  }, { times: 1 })
  await page.getByRole('button', { name: 'Import CSV' }).click()
  await expect(page.getByRole('alert')).toContainText('Retry the same CSV in this tab to recover the import receipt.')
  expect(lostKey).toMatch(/^[0-9a-f-]{36}$/)
  expect(lostReceipt).toMatchObject({ batch_id: expect.any(String), imported: 1 })
  await page.reload()
  await page.getByLabel('Import mode').selectOption('enrich')
  const enriched = await uploadInBrowser(validEnrichment, reviewedPath)
  expect(await enriched.request().headerValue('x-passport-review')).toBe(reviewHash)
  if (reviewApi) {
    // Committed retries recover their receipt even if the current projection has changed.
    const replay = await request.post(reviewApi + reviewedPath, {
      params: { mode: 'enrich' }, headers: { ...reviewHeaders, 'Idempotency-Key': lostKey }, data: validEnrichment,
    })
    expect(replay.status()).toBe(201)
    expect(await replay.json()).toEqual(lostReceipt)
  }
  expect(enriched.status()).toBe(201)
  expect((await enriched.request().allHeaders())['idempotency-key']).toBe(lostKey)
  await expect(page.getByRole('status')).toContainText('1 passport imported.')
  const receipt = await enriched.json()
  expect(receipt).toEqual(lostReceipt)
  await page.getByRole('status').screenshot({ path: info.outputPath('recovered-passport-receipt.png'), animations: 'disabled' })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT id, encode(source_sha256, 'hex') FROM accession_passport_imports WHERE request_id='${lostKey}';
    SELECT count(*) FROM accession_passports WHERE accession_id='${accessionId}'; ROLLBACK;`))
    .toBe(`${receipt.batch_id}|${createHash('sha256').update(validEnrichment).digest('hex')}\n1`)

  const keyed = { ...previewHeaders, 'Idempotency-Key': lostKey }
  for (const submission of [
    { params: { mode: 'enrich' }, headers: keyed, data: validEnrichment.replace('Rice', 'rice') },
    { params: { mode: 'register' }, headers: keyed, data: validEnrichment },
    { params: { mode: 'enrich' }, headers: await credentials(request, colleague, password), data: validEnrichment },
  ]) {
    const denied = await request.post(passportImport, {
      ...submission, headers: { ...submission.headers, 'Content-Type': 'text/csv', 'Idempotency-Key': lostKey },
    })
    expect(denied.status()).toBe(409)
    expect(await denied.json()).toEqual({ message: 'This import request identifier already belongs to a different submission' })
  }
  const malformedKey = await request.post(passportImport, {
    params: { mode: 'enrich' }, headers: { ...previewHeaders, 'Idempotency-Key': 'malformed' }, data: validEnrichment,
  })
  expect(malformedKey.status()).toBe(400)
  const stale = await request.post(`${accessions}/passports/import`, {
    params: { mode: 'enrich' }, headers: previewHeaders, data: validEnrichment,
  })
  expect(stale.status()).toBe(409)

  const rollbackNumber = `ROLLBACK-${prefix}`
  const conflictedNumber = `Z-CONFLICT-${prefix}`
  const conflictingCsv = `${expandedPassportHeader}${rollbackNumber},,Rice,https://example.test/rollback/${prefix},,,,other.catalog,000R\n` +
    `${conflictedNumber},,Rice,https://example.test/conflict/${prefix},,,,fixture.catalog,000R\n`
  const duplicatePreview = await request.post(previewPath, { headers: previewHeaders, data: conflictingCsv })
  expect(duplicatePreview.status()).toBe(409)
  const failedRequestId = randomUUID()
  const duplicateReference = await request.post(`${accessions}/passports/import`, {
    headers: { ...previewHeaders, 'Idempotency-Key': failedRequestId }, data: conflictingCsv,
  })
  expect(duplicateReference.status()).toBe(409)
  expect(await duplicateReference.json()).toMatchObject({ message: expect.stringContaining('CSV record 3') })
  expect(await duplicatePreview.json()).toEqual(await duplicateReference.json())
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accessions WHERE number IN ('${rollbackNumber}', '${conflictedNumber}');
    SELECT count(*) FROM accession_passport_imports WHERE mode='register' OR request_id='${failedRequestId}';
    ROLLBACK;`)).toBe('0\n0')

  const passportNumber = `000-${randomUUID()}`
  const blankNumber = '0007'
  const formulaName = '=1+2, "early"'
  const registeredPui = `https://example.test/material/${passportNumber}`
  const blankPui = `https://example.test/material/${blankNumber}`
  const registrationCsv = `${passportHeader}${passportNumber},"=1+2, ""early""",Barley,${registeredPui}\n${blankNumber},,Barley,${blankPui}\n`
  const validRegistration = await request.post(previewPath, { headers: previewHeaders, data: registrationCsv })
  expect(validRegistration.status()).toBe(200)
  expect(await validRegistration.json()).toEqual({ valid: 2 })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accessions WHERE number IN ('${passportNumber}', '${blankNumber}'); ROLLBACK;`)).toBe('0')
  await page.getByLabel('Import mode').selectOption('register')
  await expect(review).toHaveCount(0)
  await expect(sharing).toHaveCount(0)
  await page.getByLabel('Accession CSV').setInputFiles({
    name: 'registration.csv', mimeType: 'text/csv', buffer: Buffer.from(registrationCsv),
  })
  await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
  await expect(sharing).toContainText('No external references in this file')
  await expect(sharing.getByRole('row').filter({ hasText: 'externalReferences' })).toContainText('No values')
  await expect(review.getByText(formulaName, { exact: true })).toBeVisible()
  await review.getByRole('combobox', { name: 'CSV record' }).selectOption({ label: '0007 · Record 3' })
  await expect(review.getByText(blankPui, { exact: true })).toBeVisible()
  await expect(review.getByText(formulaName, { exact: true })).toHaveCount(0)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accessions WHERE number IN ('${passportNumber}', '${blankNumber}');
    SELECT count(*) FROM accession_passport_imports WHERE mode='register'; ROLLBACK;`)).toBe('0\n0')
  await page.screenshot({ path: info.outputPath('accession-passport-record-review.png'), animations: 'disabled' })
  const registered = await uploadInBrowser(registrationCsv, `${accessions}/passports/import`)
  expect(registered.status()).toBe(201)
  const registrationReceipt = await registered.json()
  await expect(page.getByRole('status')).toContainText('2 passports imported.')
  await expect(review).toHaveCount(0)
  const batchFilter = { import_batch_id: registrationReceipt.batch_id }
  const batchCatalogPath = `${accessions}/catalog`
  const batchAccessions: { id: string; number: string }[] = JSON.parse(postgres(`
    BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT json_agg(json_build_object('id', a.id, 'number', a.number) ORDER BY a.id)
    FROM accessions a JOIN accession_passports p ON (a.tenant_id, a.id)=(p.tenant_id, p.accession_id)
    WHERE p.batch_id='${registrationReceipt.batch_id}';
    ROLLBACK;`))
  const batchAccessionIds = batchAccessions.map(row => row.id)
  expect(batchAccessions.map(row => row.number).sort()).toEqual([passportNumber, blankNumber].sort())
  const batchPage = await request.get(batchCatalogPath, {
    headers: readerHeaders, params: { ...batchFilter, limit: 1, offset: 1 },
  })
  expect(batchPage.status()).toBe(200)
  expect(await batchPage.json()).toMatchObject({
    data: [expect.objectContaining(batchAccessions[1])],
    pagination: { total: 2, limit: 1, offset: 1 },
  })
  const foreignCatalog = await request.get(batchCatalogPath, { headers: anotherOrganization, params: batchFilter })
  expect(foreignCatalog.status()).toBe(200)
  expect(await foreignCatalog.json()).toMatchObject({ data: [], pagination: { total: 0 } })
  expect((await request.get(batchCatalogPath, { params: batchFilter })).status()).toBe(401)
  expect((await request.get(batchCatalogPath, { headers: noAccessHeaders, params: batchFilter })).status()).toBe(403)
  const absentBatch = await request.get(batchCatalogPath, {
    headers: readerHeaders, params: { import_batch_id: randomUUID() },
  })
  expect(absentBatch.status()).toBe(200)
  expect(await absentBatch.json()).toMatchObject({ data: [], pagination: { total: 0 } })
  const enrichmentCatalog = await request.get(batchCatalogPath, {
    headers: readerHeaders, params: { import_batch_id: receipt.batch_id },
  })
  expect(enrichmentCatalog.status()).toBe(200)
  expect(await enrichmentCatalog.json()).toMatchObject({
    data: [expect.objectContaining({ id: accessionId, number: first, name: 'Pilot, Alpha' })],
    pagination: { total: 1 },
  })
  const batchExportPath = `${accessions}/passports/imports/${registrationReceipt.batch_id}/export`
  const batchHead = await request.head(batchExportPath, { headers: readerHeaders })
  expect(batchHead.status()).toBe(200)
  expect(batchHead.headers()['x-passport-export-id']).toBeUndefined()
  expect(await batchHead.body()).toHaveLength(0)
  expect((await request.get(batchExportPath)).status()).toBe(401)
  expect((await request.get(batchExportPath, { headers: noAccessHeaders })).status()).toBe(403)
  expect((await request.get(batchExportPath, { headers: anotherOrganization })).status()).toBe(404)
  expect((await request.get(`${accessions}/passports/imports/${randomUUID()}/export`, { headers: readerHeaders })).status()).toBe(404)
  const exportedBatchResponse = page.waitForResponse(response => new URL(response.url()).pathname === batchExportPath)
  const exportedBatchDownload = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export imported passports', exact: true }).click()
  const exportedBatchFile = await exportedBatchDownload
  const batchCsvPath = info.outputPath('imported-passport-batch.csv')
  await exportedBatchFile.saveAs(batchCsvPath)
  const batchCsv = await readFile(batchCsvPath)
  const batchHash = createHash('sha256').update(batchCsv).digest('hex')
  const exportedBatchHeaders = (await exportedBatchResponse).headers()
  const batchExportId = exportedBatchHeaders['x-passport-export-id']
  expect(batchExportId).toMatch(/^[a-f0-9-]{36}$/)
  expect(batchHash).toBe(batchHead.headers()['x-passport-export-sha256'])
  expect(exportedBatchHeaders['x-passport-export-sha256']).toBe(batchHash)
  expect(batchCsv.toString()).toContain(`"text:${passportNumber}"`)
  expect(batchCsv.toString()).toContain(`"text:${blankNumber}"`)
  expect(batchCsv.toString()).not.toContain(first)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT array_to_string(e.accession_ids,','), e.csv_sha256, e.actor_subject=u.id::text, e.recorded_at IS NOT NULL
    FROM accession_passport_exports e CROSS JOIN users u WHERE e.id='${batchExportId}' AND u.email='${owner}';
    ROLLBACK;`)).toBe(`${batchAccessionIds.join(',')}|${batchHash}|t|t`)
  const batchStatus = page.getByRole('status', { name: 'Verified batch export' })
  await expect(batchStatus).toContainText(batchHash)
  await batchStatus.screenshot({ path: info.outputPath('passport-batch-export.png'), animations: 'disabled' })
  await page.getByRole('link', { name: 'Review imported accessions' }).click()
  await expect(page).toHaveURL(new RegExp(`import_batch_id=${registrationReceipt.batch_id}`))
  const catalogRows = page.getByRole('table').getByRole('row')
  await expect(catalogRows).toHaveCount(3)
  await expect(page.getByRole('link', { name: first, exact: true })).toHaveCount(0)
  const compared = await compareImportPage(page, batchAccessionIds, tenant, owner, info.outputPath('batch-brapi-comparison.png'))
  const checkPage = page.getByRole('button', { name: 'Compare this page with BrAPI' })
  const results = page.getByRole('list', { name: 'Compared accessions' })
  const lastPath = '/brapi/v2/germplasm/' + batchAccessionIds[1]
  await page.route(url => url.pathname === lastPath, route => route.abort('failed'), { times: 1 })
  await checkPage.click()
  await expect(page.getByRole('alert')).toContainText('Could not compare every accession')
  await expect(results).toHaveCount(0)
  await page.route(url => url.pathname === lastPath, async route => {
    const response = await route.fetch()
    const body = await response.json()
    body.result.defaultDisplayName = 'Changed response'
    await route.fulfill({ response, json: body })
  }, { times: 1 })
  await checkPage.click()
  await expect(results.getByRole('listitem').nth(1)).toContainText('Differs in defaultDisplayName')
  await expect(results.getByRole('listitem').first()).toContainText('Returned values match')
  await page.getByRole('region', { name: 'BrAPI page comparison' }).screenshot({
    path: info.outputPath('batch-brapi-difference.png'), animations: 'disabled',
  })
  const blankId = batchAccessions.find(accession => accession.number === blankNumber)?.id
  await page.getByRole('link', { name: blankNumber, exact: true }).click()
  await expect(page).toHaveURL(new RegExp(`/accessions/${blankId}\\?import_batch_id=${registrationReceipt.batch_id}`))
  await page.getByRole('link', { name: 'Back to Accessions' }).click()
  await expect(catalogRows).toHaveCount(3)
  await page.getByRole('textbox', { name: 'Search by accession number or name' }).fill(blankNumber)
  await page.getByRole('button', { name: 'Search', exact: true }).click()
  await expect(catalogRows).toHaveCount(2)
  await expect(results).toHaveCount(0)
  await compareImportPage(page, [blankId!], tenant, owner, info.outputPath('filtered-brapi-comparison.png'))
  await page.reload()
  await expect(results).toHaveCount(0)
  await expect(catalogRows).toHaveCount(2)
  await expect(page.getByRole('link', { name: blankNumber, exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Clear search' }).click()
  await expect(catalogRows).toHaveCount(3)
  await page.screenshot({ path: info.outputPath('passport-batch-catalog.png'), animations: 'disabled' })
  await page.getByRole('link', { name: 'Show all accessions' }).click()
  await expect(page.getByRole('link', { name: first, exact: true })).toBeVisible()
  await expect(checkPage).toHaveCount(0)
  await page.goto(`/seed-bank/accessions?import_batch_id=${receipt.batch_id}`)
  await compareImportPage(page, [accessionId!], tenant, owner, info.outputPath('enriched-brapi-comparison.png'), fields)
  const nativePassport = await request.get(`${accessions}/${accessionId}/passport`, { headers: ownerHeaders })
  const passport = await nativePassport.json()
  const storedCreation = JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT json_build_object('batch_id', i.id, 'mode', i.mode, 'actor_issuer', i.actor_issuer,
      'actor_subject', u.id::text, 'recorded_at', i.recorded_at, 'source_sha256', encode(i.source_sha256, 'hex'))
      FROM accession_passport_imports i JOIN users u ON i.actor_subject=u.id::text
    WHERE i.id='${receipt.batch_id}' AND u.email='${owner}'; ROLLBACK;`)) as PassportCreation
  expect(storedCreation.source_sha256).toBe(createHash('sha256').update(validEnrichment).digest('hex'))
  expect(passport).toMatchObject({
    accession_id: accessionId, number: first, common_crop_name: 'Rice', germplasm_pui: enrichedPui,
    ...optionalPassport,
    creation: { ...storedCreation, recorded_at: expect.any(String) },
  })
  const passportCreation = passport.creation as PassportCreation
  expect(Date.parse(passportCreation.recorded_at)).toBe(Date.parse(storedCreation.recorded_at))
  await page.goto(`/seed-bank/accessions/${accessionId}`)
  await expect(page.getByRole('heading', { name: first, exact: true })).toBeVisible()
  await expect(page.getByText(enrichedPui, { exact: true })).toBeVisible()
  await page.reload()
  await expect(page.getByText(enrichedPui, { exact: true })).toBeVisible()
  for (const value of Object.values(optionalPassport)) {
    await expect(page.getByText(value, { exact: true })).toBeVisible()
  }
  const creation = page.getByRole('region', { name: 'Passport creation' })
  await expect(creation.getByText('Added to existing accession', { exact: true })).toBeVisible()
  await expect(creation.getByText(passportCreation.actor_subject, { exact: true })).toBeVisible()
  await expect(creation.locator('time')).toHaveAttribute('datetime', passportCreation.recorded_at)
  await expect(creation.getByText(receipt.batch_id, { exact: true })).toBeVisible()
  await expect(creation.getByText(storedCreation.source_sha256, { exact: true })).toBeVisible()
  await creation.scrollIntoViewIfNeeded()
  await page.screenshot({ path: info.outputPath('enriched-accession-passport.png'), animations: 'disabled' })
  await verifySourceCsv(page, validEnrichment, info.outputPath('source-csv-match.png'))
  await compareSavedPassport(page, accessionId!, tenant, owner, info.outputPath('passport-comparison.png'))
  if (reviewApi) {
    // Use the second real API and original identity against the same isolated database.
    const path = `/brapi/v2/germplasm/${accessionId}`
    await page.route(url => url.pathname === path, async route => {
      await route.fulfill({ response: await route.fetch({ url: reviewApi + path }) })
    }, { times: 1 })
    const alternate = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS === 'genus,countryOfOriginCode' ? 'full' : 'compatibility'
    await compareSavedPassport(page, accessionId!, tenant, owner, info.outputPath(`passport-comparison-${alternate}.png`), alternate)
  }
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT mode, record_count, actor_subject <> '' FROM accession_passport_imports WHERE id='${receipt.batch_id}';
    ROLLBACK;`)).toBe('enrich|1|t')

  const secondPage = await request.get(`${accessions}/catalog`, {
    headers: ownerHeaders, params: { search: prefix, limit: 1, offset: 1 },
  })
  expect(secondPage.ok()).toBeTruthy()
  expect(await secondPage.json()).toMatchObject({
    data: [{ number: second }], pagination: { total: 3, limit: 1, offset: 1 },
  })

  const brapi = await request.get(`/brapi/v2/germplasm/${accessionId}`, { headers: ownerHeaders })
  expect(brapi.ok()).toBeTruthy()
  const passportProfile = process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1'
  const brapiPassport = (await brapi.json()).result
  if (passportProfile) expectBrApiPassport(brapiPassport, accessionId!, first, enrichedPui)
  else expect(brapiPassport).toMatchObject({ germplasmDbId: accessionId, accessionNumber: first })
  const nativeRead = await request.get(`${accessions}/${accessionId}/passport`, { headers: readerHeaders })
  expect(nativeRead.status()).toBe(200)
  expect(nativeRead.headers()['cache-control']).toBe('no-store')
  expect(await nativeRead.json()).toMatchObject({
    accession_id: accessionId, number: first, germplasm_pui: enrichedPui, creation: passportCreation,
  })
  const registeredId = postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT id FROM accessions WHERE number='${passportNumber}'; ROLLBACK;`)
  const newPassport = await request.get(`${accessions}/${registeredId}/passport`, { headers: readerHeaders })
  expect(newPassport.status()).toBe(200)
  expect(await newPassport.json()).toMatchObject({
    accession_id: registeredId, number: passportNumber,
    creation: {
      batch_id: registrationReceipt.batch_id, mode: 'register',
      actor_issuer: passportCreation.actor_issuer, actor_subject: passportCreation.actor_subject,
      source_sha256: createHash('sha256').update(registrationCsv).digest('hex'),
    },
  })
  const readIds = [...compared, checkReadReceipt(nativeRead.headers()['x-passport-read-id'], tenant, readOnly, 'seed_bank_detail', [accessionId!])]
  if (passportProfile) {
    expect(brapi.headers()['cache-control']).toBe('no-store')
    readIds.push(checkReadReceipt(brapi.headers()['x-passport-read-id'], tenant, owner, 'brapi_detail', [accessionId!]))
    const enrichedList = await request.get('/brapi/v2/germplasm', {
      headers: readerHeaders, params: { germplasmDbId: accessionId! },
    })
    expect(enrichedList.status()).toBe(200)
    expect((await enrichedList.json()).result.data).toEqual([brapiPassport])
    readIds.push(checkReadReceipt(enrichedList.headers()['x-passport-read-id'], tenant, readOnly, 'brapi_list', [accessionId!]))
    const list = await request.get('/brapi/v2/germplasm', {
      headers: readerHeaders, params: { commonCropName: 'Barley', pageSize: 2 },
    })
    expect(list.status()).toBe(200)
    expect(list.headers()['cache-control']).toBe('no-store')
    const records = (await list.json()).result.data as { germplasmDbId: string; accessionNumber: string }[]
    expect(records.map(record => record.accessionNumber).sort()).toEqual([blankNumber, passportNumber].sort())
    readIds.push(checkReadReceipt(list.headers()['x-passport-read-id'], tenant, readOnly, 'brapi_list', records.map(record => record.germplasmDbId)))
  } else {
    expect(brapi.headers()['x-passport-read-id']).toBeUndefined()
  }
  const outsiderHeaders = await credentials(request, outsider, password)
  const receiptCounts = `BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*) FROM accession_passport_reads; ROLLBACK;
    BEGIN; SET LOCAL app.current_tenant='${otherTenant}';
    SELECT count(*) FROM accession_passport_reads; ROLLBACK;
    SELECT count(*) FROM accession_passport_reads;`
  const beforeDeniedReads = postgres(receiptCounts)
  expect(beforeDeniedReads.split('\n').slice(1)).toEqual(['0', '0'])
  expect((await request.get(`${accessions}/${accessionId}/passport`, { headers: outsiderHeaders })).status()).toBe(404)
  expect((await request.get(`${accessions}/${accessionId}/passport`, { headers: noAccessHeaders })).status()).toBe(403)
  const nativeHead = await request.head(`${accessions}/${accessionId}/passport`, { headers: readerHeaders })
  expect(nativeHead.status()).toBe(200)
  expect(nativeHead.headers()['x-passport-read-id']).toBeUndefined()
  if (passportProfile) {
    expect((await request.get(`/brapi/v2/germplasm/${accessionId}`, { headers: outsiderHeaders })).status()).toBe(404)
    const empty = await request.get('/brapi/v2/germplasm', {
      headers: readerHeaders, params: { accessionNumber: `ABSENT-${prefix}` },
    })
    expect(empty.status()).toBe(200)
    expect((await empty.json()).result.data).toEqual([])
    expect(empty.headers()['x-passport-read-id']).toBeUndefined()
    const brapiHead = await request.head(`/brapi/v2/germplasm/${accessionId}`, { headers: readerHeaders })
    expect(brapiHead.status()).toBe(200)
    expect(brapiHead.headers()['x-passport-read-id']).toBeUndefined()
  }
  expect(postgres(receiptCounts)).toBe(beforeDeniedReads)
  expect((await request.post(`${accessions}/passports/import`, {
    headers: { ...readerHeaders, 'Content-Type': 'text/csv' },
    data: `${passportHeader}denied,,Rice,https://example.test/material/denied\n`,
  })).status()).toBe(403)
  expect((await request.get(`${accessions}/${accessionId}`, { headers: outsiderHeaders })).status()).toBe(404)
  const outsiderCatalog = await request.get(`${accessions}/catalog?search=${prefix}`, { headers: outsiderHeaders })
  expect((await outsiderCatalog.json()).data).toEqual([])

  const exportPath = `${accessions}/passports/export`
  expect((await request.get(exportPath)).status()).toBe(401)
  expect((await request.get(exportPath, { headers: noAccessHeaders })).status()).toBe(403)
  expect((await request.get(exportPath, { headers: outsiderHeaders })).status()).toBe(422)
  const head = await request.head(exportPath, { headers: readerHeaders, params: { search: passportNumber } })
  const receiptsBeforeDownload = postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT count(*) FROM accession_passport_exports; ROLLBACK;`)
  expect({
    status: head.status(),
    receipt: head.headers()['x-passport-export-id'],
    receipts: receiptsBeforeDownload,
  }).toEqual({ status: 200, receipt: undefined, receipts: '1' })
  expect(await head.body()).toHaveLength(0)
  expect((await request.head(exportPath, { headers: noAccessHeaders })).status()).toBe(403)
  expect((await request.head(exportPath, { headers: outsiderHeaders })).status()).toBe(422)
  const readerExport = await request.get(exportPath, { headers: readerHeaders, params: { search: passportNumber } })
  expect(readerExport.ok()).toBeTruthy()
  expect(readerExport.headers()['cache-control']).toBe('no-store')
  expect(readerExport.headers()['content-disposition']).toContain('attachment')
  expect(readerExport.headers()['x-passport-export-id']).toMatch(/^[0-9a-f-]{36}$/)
  const readerSha256 = createHash('sha256').update(await readerExport.body()).digest('hex')
  expect(readerExport.headers()['x-passport-export-sha256']).toBe(readerSha256)
  expect(head.headers()['x-passport-export-sha256']).toBe(readerSha256)
  expect(await readerExport.text()).toContain(`"text:${passportNumber}"`)
  expect(await readerExport.text()).not.toContain(blankNumber)

  await page.goto('/seed-bank/accessions')
  await page.route(url => url.pathname === exportPath, async route => {
    const response = await route.fetch()
    const bytes = Buffer.from(await response.body())
    bytes[0] = 0x58
    await route.fulfill({ response, body: bytes })
  }, { times: 1 })
  const generatedDownloads: string[] = []
  page.on('download', file => generatedDownloads.push(file.suggestedFilename()))
  await page.getByRole('button', { name: 'Export passport CSV' }).click()
  await expect(page.getByRole('alert')).toContainText('The passport CSV checksum did not match its receipt.')
  expect(generatedDownloads).toEqual([])

  const browserExport = page.waitForResponse(response => new URL(response.url()).pathname === exportPath)
  const download = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export passport CSV' }).click()
  const csv = await download
  expect(csv.suggestedFilename()).toBe('accession-passports.csv')
  await csv.saveAs(info.outputPath('accession-passports.csv'))
  const csvBytes = await readFile(info.outputPath('accession-passports.csv'))
  const browserSha256 = createHash('sha256').update(csvBytes).digest('hex')
  const exportHeaders = (await browserExport).headers()
  expect(exportHeaders['x-passport-export-sha256']).toBe(browserSha256)
  const verified = page.getByRole('status', { name: 'Verified passport export' })
  await expect(verified).toContainText(exportHeaders['x-passport-export-id'])
  await expect(verified).toContainText(browserSha256)
  await verified.screenshot({ path: info.outputPath('accession-passport-export.png'), animations: 'disabled' })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT csv_sha256, cardinality(accession_ids) FROM accession_passport_exports
    WHERE id='${exportHeaders['x-passport-export-id']}'; ROLLBACK;`)).toBe(`${browserSha256}|3`)
  expect(csvBytes.toString()).toContain('"text:=1+2, ""early"""')
  expect(csvBytes.toString()).not.toContain(manual)
  const reimport = { headers: { ...outsiderHeaders, 'Content-Type': 'text/csv', 'Idempotency-Key': lostKey }, data: csvBytes }
  const reimported = await Promise.all([1, 2].map(() => request.post(`${accessions}/passports/import`, reimport)))
  for (const completed of reimported) expect(completed.status(), await completed.text()).toBe(201)
  expect(await reimported[0].json()).toMatchObject({ imported: 3 })
  expect(await reimported[1].json()).toEqual(await reimported[0].json())

  function passportsFor(tenantId: string) {
    return JSON.parse(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenantId}';
      SELECT json_agg(row_to_json(passport_values) ORDER BY number) FROM (
        SELECT a.number, a.name, p.common_crop_name, p.germplasm_pui, p.genus, p.species,
               p.country_of_origin_code, p.external_reference_source, p.external_reference_id
        FROM accession_passports p
        JOIN accessions a ON (a.tenant_id,a.id)=(p.tenant_id,p.accession_id)
        WHERE p.tenant_id='${tenantId}'
      ) passport_values; ROLLBACK;`))
  }
  expect(passportsFor(tenant)).toEqual(expect.arrayContaining([
    expect.objectContaining({ number: passportNumber, name: formulaName, common_crop_name: 'Barley', germplasm_pui: registeredPui }),
    expect.objectContaining({ number: blankNumber, name: null, common_crop_name: 'Barley', germplasm_pui: blankPui, genus: null }),
    expect.objectContaining({ number: first, ...optionalPassport }),
  ]))
  expect(passportsFor(otherTenant)).toEqual(passportsFor(tenant))
  if (process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1') {
    const importedPage = await request.get('/brapi/v2/germplasm', {
      headers: outsiderHeaders, params: { accessionNumber: blankNumber },
    })
    expect(importedPage.ok()).toBeTruthy()
    const [record] = (await importedPage.json()).result.data
    expect(record).toMatchObject({ accessionNumber: blankNumber, commonCropName: 'Barley', germplasmPUI: blankPui })
    const importedDetail = await request.get(`${accessions}/${record.germplasmDbId}/passport`, { headers: outsiderHeaders })
    expect(await importedDetail.json()).toMatchObject({ accession_id: record.germplasmDbId, number: blankNumber })
  }
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT cardinality(e.accession_ids), e.actor_subject = u.id::text, e.recorded_at IS NOT NULL, e.csv_sha256
    FROM accession_passport_exports e CROSS JOIN users u WHERE u.email='${readOnly}'
      AND e.id='${readerExport.headers()['x-passport-export-id']}'; ROLLBACK;`)).toBe(`1|t|t|${readerSha256}`)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${otherTenant}';
    SELECT count(*) FROM accession_passport_exports; ROLLBACK;`)).toBe('0')
  expect(postgres(`SELECT NOT has_table_privilege(current_user,'accession_passport_exports','UPDATE')
    AND NOT has_table_privilege(current_user,'accession_passport_exports','DELETE');`)).toBe('t')

  function rowsFor(tenantId: string) {
    return postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenantId}';
      SELECT id,number,coalesce(name,'') FROM accessions WHERE left(number,length('${prefix}'))='${prefix}' ORDER BY number;
      ROLLBACK;`)
  }
  expect(rowsFor(tenant).split('\n')).toEqual([`${accessionId}|${first}|Pilot, Alpha`, expect.stringMatching(new RegExp(`\\|${second}\\|$`))])
  expect(rowsFor(otherTenant)).toMatch(new RegExp(`^[^|]+\\|${first}\\|Pilot, Alpha$`))
  const legacy = await upload(`number,name\nLEGACY-${prefix},Legacy CSV client\n`, outsiderHeaders)
  expect(legacy.status()).toBe(201)
  expect(await legacy.json()).toEqual({ imported: 1 })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${otherTenant}';
    SELECT count(*) FROM accession_csv_imports WHERE request_id IS NULL AND source_sha256 IS NULL
       AND cardinality(accession_ids)=1; ROLLBACK;`)).toBe('1')
  expect(postgres('SELECT count(*) FROM accession_csv_imports')).toBe('0')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant = '${tenant}';
    SELECT id, number, name FROM accessions WHERE id='${manualId}'; ROLLBACK;`))
    .toBe(`${manualId}|${manual}|Pilot manual entry`)

  const firstReviewed = `A-STALE-${prefix}`
  const lastReviewed = `Z-STALE-${prefix}`
  const staleCsv = `${expandedPassportHeader}${firstReviewed},First reviewed row,Rice,https://example.test/germplasm/${firstReviewed},Oryza,sativa,IND,,\n` +
    `${lastReviewed},Last reviewed row,Barley,https://example.test/germplasm/${lastReviewed},Hordeum,vulgare,,,\n`
  await page.getByRole('link', { name: 'Import CSV' }).click()
  await page.getByLabel('Import mode').selectOption('register')
  await page.getByLabel('Accession CSV').setInputFiles({
    name: 'stale-preview.csv', mimeType: 'text/csv', buffer: Buffer.from(staleCsv),
  })
  await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
  await expect(page.getByRole('status')).toHaveText('2 passports are ready to import.')
  await review.getByRole('combobox', { name: 'CSV record' }).selectOption({ label: `${lastReviewed} · Record 3` })
  await expect(review.getByText('Last reviewed row', { exact: true })).toBeVisible()
  const winner = await request.post(accessions, {
    headers: await credentials(request, colleague, password),
    data: { number: lastReviewed, name: 'Registered by colleague' },
  })
  expect(winner.status()).toBe(200)
  const winnerId = (await winner.json()).id
  const readImportState = () => postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT id, number, name FROM accessions WHERE number IN ('${firstReviewed}', '${lastReviewed}') ORDER BY number;
    SELECT count(*) FROM accession_passports;
    SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)
  const beforeStaleCommit = readImportState()
  expect(beforeStaleCommit).toBe(`${winnerId}|${lastReviewed}|Registered by colleague\n3\n2`)
  const rejectedCommit = page.waitForResponse(response =>
    new URL(response.url()).pathname === reviewedPath && response.request().method() === 'POST',
  )
  await page.getByRole('button', { name: 'Import CSV', exact: true }).click()
  expect((await rejectedCommit).status()).toBe(409)
  const staleAlert = page.getByRole('alert')
  await expect(staleAlert).toContainText('CSV record 3 conflicts with an existing accession or passport identifier')
  await expect(review).toHaveCount(0)
  expect(readImportState()).toBe(beforeStaleCommit)
  await staleAlert.screenshot({ path: info.outputPath('stale-passport-preview-conflict.png'), animations: 'disabled' })

  const unkeyedNumber = `UNKEYED-${prefix}`
  const unkeyed = await request.post(passportImport, {
    headers: { ...outsiderHeaders, 'Content-Type': 'text/csv' },
    data: `${passportHeader}${unkeyedNumber},,Rice,https://example.test/unkeyed/${prefix}\n`,
  })
  expect(unkeyed.status()).toBe(201)
  const unkeyedBatch = await unkeyed.json()
  const unkeyedAccessionId = postgres(`BEGIN; SET LOCAL app.current_tenant='${otherTenant}';
    SELECT accession_id FROM accession_passports WHERE batch_id='${unkeyedBatch.batch_id}'; ROLLBACK;`)
  const legacyRead = await request.get(`${accessions}/${unkeyedAccessionId}/passport`, { headers: outsiderHeaders })
  expect(legacyRead.status()).toBe(200)
  expect((await legacyRead.json()).creation).not.toHaveProperty('source_sha256')
  const legacyPage = await browser.newPage({ baseURL })
  try {
    await signIn(legacyPage, outsider, password)
    await legacyPage.goto(`/seed-bank/accessions/${unkeyedAccessionId}`)
    await expect(legacyPage.getByRole('region', { name: 'Passport creation' }).getByText('Checksum unavailable', { exact: true })).toBeVisible()
    await expect(legacyPage.getByLabel('Original CSV file')).toHaveCount(0)
  } finally {
    await legacyPage.close()
  }

  if (process.env.SEEDBANK_PILOT_RESTART_STATE) {
    expect(accessionId).toBeTruthy()
    const fixture: RecoveryFixture = {
      owner, readOnly, outsider, otherTenant, tenant, accessionId: accessionId!, first, enrichedPui,
      exportId: readerExport.headers()['x-passport-export-id'],
      readIds,
      passportCreation, unkeyedAccessionId,
      stalePreviewNumbers: [firstReviewed, lastReviewed],
      batchExport: { batchId: registrationReceipt.batch_id, receiptId: batchExportId, csvPath: batchCsvPath, accessionIds: batchAccessionIds },
      csvPath: info.outputPath('accession-passports.csv'),
      replay: { key: lostKey, csv: validEnrichment, receipt },
      basicReplay: { key: basicKey, csv: basicCsv, receipt: basicReceipt },
    }
    const snapshot = recoverySnapshot(fixture)
    expect(snapshot).toMatchObject({
      two_column: { id: basicReceipt.batch_id, accession_ids: [accessionId, expect.any(String)] },
      basic_accessions: [{ id: accessionId, number: first, name: 'Pilot, Alpha' }, { number: second, name: null }],
      passport_import: { id: receipt.batch_id, record_count: 1, mode: 'enrich' },
      passport_export: { id: fixture.exportId, csv_sha256: readerSha256 },
      batch_export: { id: batchExportId, accession_ids: batchAccessionIds, csv_sha256: batchHash },
      passport_reads: expect.arrayContaining(readIds.map(id => expect.objectContaining({ id }))),
      passport: { accession_id: accessionId, batch_id: receipt.batch_id },
      stale_preview_accessions: [{ id: winnerId, number: lastReviewed, name: 'Registered by colleague' }],
    })
    await writeFile(process.env.SEEDBANK_PILOT_RESTART_STATE, JSON.stringify({ ...fixture, snapshot }), { mode: 0o600 })
  }
  console.log(`Verified persisted accession ${accessionId} from synthetic account ${owner}.`)
})

function passportBatchValues(tenant: string, batch: string) {
  return postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*), min(a.number), md5(jsonb_agg(jsonb_build_array(a.number, a.name,
      to_jsonb(p) - ARRAY['tenant_id','accession_id','batch_id']) ORDER BY a.number)::text)
    FROM accession_passports p JOIN accessions a ON (a.tenant_id,a.id)=(p.tenant_id,p.accession_id)
    WHERE p.batch_id='${batch}'; ROLLBACK;`)
}

test('round-trips an encoded passport batch above the template size limit', async ({ request, page }, info) => {
  // Include two cross-page comparisons and their read receipts in the workflow budget.
  test.setTimeout(300_000)
  const maxTemplate = 256 * 1024
  const password = process.env.SEEDBANK_PILOT_TEST_PASSWORD ?? randomUUID()
  const importPath = `${accessions}/passports/import`
  const previewPath = `${accessions}/passports/preview`
  const accounts = ['source', 'recipient'].map(label => ({
    email: `large-passports-${label}-${randomUUID()}@example.test`, tenant: randomUUID(), org: randomUUID(),
  }))
  for (const { email, tenant, org } of accounts) {
    expect((await request.post('/api/auth/register', { data: { email, password, name: 'Large passport fixture' } })).ok()).toBeTruthy()
    postgres(`BEGIN;
      INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
      VALUES ('${org}', 'Large passport fixture', 'local', '${org}', '${tenant}', 'active');
      WITH membership AS (
        INSERT INTO memberships (id,user_id,organization_id,role,status)
        SELECT gen_random_uuid(),id,'${org}','member','active' FROM users WHERE email='${email}' RETURNING id
      ) INSERT INTO membership_permissions (membership_id,permission)
      SELECT id,permission FROM membership
      CROSS JOIN (VALUES ('germplasm:accession:read'),('germplasm:accession:write')) grants(permission);
      COMMIT;`)
  }
  const [source, recipient] = accounts
  const sourceHeaders = await credentials(request, source.email, password)
  const recipientHeaders = await credentials(request, recipient.email, password)
  const name = 'x'.repeat(220)
  const template = (count: number) => passportHeader + Array.from({ length: count }, (_, index) => {
    const number = String(index + 1).padStart(6, '0')
    return `${number},${name},Rice,https://example.test/germplasm/${number}\n`
  }).join('')
  const normal = template(930)
  const oversized = template(980)
  expect(Buffer.byteLength(normal)).toBeLessThanOrEqual(maxTemplate)
  expect(Buffer.byteLength(oversized)).toBeGreaterThan(maxTemplate)
  const exchangeTooLarge = Buffer.concat([Buffer.from('number:aum-text-v1,name,common_crop_name,germplasm_pui\n'), Buffer.alloc(2 * 1024 * 1024, 32)])
  for (const path of [previewPath, importPath]) {
    const headers = { ...recipientHeaders, 'Content-Type': 'text/csv' }
    const plainTooLarge = await request.post(path, { headers, data: oversized })
    expect(plainTooLarge.status()).toBe(413)
    expect(await plainTooLarge.json()).toMatchObject({ message: expect.stringContaining('256 KiB') })
    expect((await request.post(path, { headers, data: exchangeTooLarge })).status()).toBe(413)
  }
  const original = await request.post(importPath, { headers: { ...sourceHeaders, 'Content-Type': 'text/csv' }, data: normal })
  expect(original.status(), await original.text()).toBe(201)
  const originalReceipt = await original.json()
  const exported = await request.get(`${accessions}/passports/imports/${originalReceipt.batch_id}/export`, { headers: sourceHeaders })
  expect(exported.status()).toBe(200)
  const file = await exported.body()
  expect(file.length).toBeGreaterThan(maxTemplate)
  const sourceSha256 = createHash('sha256').update(file).digest('hex')
  expect(exported.headers()['x-passport-export-sha256']).toBe(sourceSha256)

  await signIn(page, recipient.email, password)
  await page.goto('/seed-bank/accessions/import')
  await page.getByLabel('Import mode').selectOption('register')
  await page.getByLabel('Accession CSV').setInputFiles({ name: 'large-passport-exchange.csv', mimeType: 'text/csv', buffer: file })
  await page.getByRole('button', { name: 'Check CSV', exact: true }).click()
  await expect(page.getByRole('status')).toHaveText('930 passports are ready to import.')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${recipient.tenant}';
    SELECT count(*) FROM accessions; SELECT count(*) FROM accession_passport_imports; ROLLBACK;`)).toBe('0\n0')
  const commit = page.waitForResponse(response => new URL(response.url()).pathname === importPath + '/reviewed' && response.request().method() === 'POST')
  await page.getByRole('button', { name: 'Import CSV', exact: true }).click()
  const imported = await commit
  expect(imported.status()).toBe(201)
  const receipt = await imported.json()
  const expected = passportBatchValues(source.tenant, originalReceipt.batch_id)
  expect(expected).toMatch(/^930\|000001\|[a-f0-9]{32}$/)
  expect(passportBatchValues(recipient.tenant, receipt.batch_id)).toBe(expected)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${recipient.tenant}';
    SELECT record_count, encode(source_sha256,'hex') FROM accession_passport_imports
    WHERE id='${receipt.batch_id}'; ROLLBACK;`)).toBe(`930|${sourceSha256}`)
  await expect(page.getByRole('status')).toContainText('930 passports imported.')
  await page.getByRole('status').screenshot({ path: info.outputPath('large-passport-exchange-import.png'), animations: 'disabled' })
  // A separate batch crosses the catalogue page boundary within the same tenant.
  const numbers = Array.from({ length: 21 }, (_, index) => String(931 + index).padStart(6, '0'))
  const batch = await request.post(importPath, {
    headers: { ...recipientHeaders, 'Content-Type': 'text/csv' },
    data: expandedPassportHeader + numbers.map(number => `${number},Private name,Rice,https://example.test/germplasm/${number},Oryza,sativa,IND,,\n`).join(''),
  })
  expect(batch.status()).toBe(201)
  const batchId = (await batch.json()).batch_id
  await page.goto('/seed-bank/accessions?import_batch_id=' + batchId)
  const panel = page.getByRole('region', { name: 'Whole batch comparison' })
  const compare = panel.getByRole('button', { name: 'Compare whole batch with BrAPI' })
  const downloadReport = panel.getByRole('button', { name: 'Download comparison JSON' })
  await compare.click()
  await expect(panel.getByRole('status')).toContainText('Checked 21 accessions ·', { timeout: 30000 })
  await expect(panel.getByRole('status')).toContainText('0 with differences')
  const download = page.waitForEvent('download')
  await downloadReport.click()
  const json = await readFile(await (await download).path(), 'utf8')
  expect(json).not.toContain('Private name')
  expect(json).not.toContain('example.test')
  const report = JSON.parse(json)
  expect(report).toMatchObject({ batchId, records: 21 })
  expect(report.rows.map((row: { number: string }) => row.number).sort()).toEqual(numbers)
  expect(new Set(report.rows.map((row: { id: string }) => row.id)).size).toBe(21)
  const passport = process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1'
  const fields = process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS?.split(',')
  const omitted = passport ? ['genus', 'species', 'countryOfOriginCode'].filter(field => fields && !fields.includes(field))
    : ['commonCropName', 'germplasmPUI', 'genus', 'species', 'countryOfOriginCode']
  for (const row of report.rows) expect(row.omissions).toEqual(omitted)
  const last = report.rows[20]
  checkReadReceipt(last.nativeReceipt, recipient.tenant, recipient.email, 'seed_bank_detail', [last.id])
  if (process.env.SEEDBANK_PILOT_PASSPORT_PROFILE === '1') {
    checkReadReceipt(last.brapiReceipt, recipient.tenant, recipient.email, 'brapi_detail', [last.id])
  } else expect(last.brapiReceipt).toBeNull()
  await panel.screenshot({ path: info.outputPath('whole-batch-comparison.png'), animations: 'disabled' })
  await page.route(url => url.pathname === '/brapi/v2/germplasm/' + last.id, route => route.abort('failed'), { times: 1 })
  await compare.click()
  await expect(panel.getByRole('alert')).toContainText('Could not verify the whole batch', { timeout: 30000 })
  await expect(downloadReport).toHaveCount(0)
  if (process.env.SEEDBANK_PILOT_RESTART_STATE) {
    await writeFile(`${process.env.SEEDBANK_PILOT_RESTART_STATE}.large`, JSON.stringify({
      tenant: recipient.tenant, batchId: receipt.batch_id, expected, sourceSha256, reviewer: recipient.email, last,
    }), { mode: 0o600 })
  }
})

test('recovers the large passport exchange after API restart or database restore', async () => {
  const statePath = process.env.SEEDBANK_PILOT_RESTART_STATE
  test.skip(!statePath, 'Requires the isolated Seed Bank recovery harness')
  const saved = JSON.parse(await readFile(`${statePath}.large`, 'utf8')) as {
    tenant: string; batchId: string; expected: string; sourceSha256: string
    reviewer: string; last: { id: string; nativeReceipt: string; brapiReceipt: string }
  }
  checkReadReceipt(saved.last.nativeReceipt, saved.tenant, saved.reviewer, 'seed_bank_detail', [saved.last.id])
  checkReadReceipt(saved.last.brapiReceipt, saved.tenant, saved.reviewer, 'brapi_detail', [saved.last.id])
  expect(passportBatchValues(saved.tenant, saved.batchId)).toBe(saved.expected)
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${saved.tenant}';
    SELECT record_count, encode(source_sha256,'hex') FROM accession_passport_imports
    WHERE id='${saved.batchId}'; ROLLBACK;`)).toBe(`930|${saved.sourceSha256}`)
})

test('recovers both Seed Bank imports and the export after API restart or database restore', async ({ page, request }, info) => {
  test.setTimeout(240_000)
  const statePath = process.env.SEEDBANK_PILOT_RESTART_STATE
  const fixturePassword = process.env.SEEDBANK_PILOT_TEST_PASSWORD
  if (!statePath || !fixturePassword) {
    test.skip(true, 'Requires the isolated Seed Bank recovery harness')
    return
  }
  const fixture: RecoveryFixture & { snapshot: unknown } = JSON.parse(await readFile(statePath, 'utf8'))
  const { owner, readOnly, outsider, otherTenant, accessionId, first, enrichedPui, csvPath, replay, basicReplay } = fixture
  expect(recoverySnapshot(fixture)).toEqual(fixture.snapshot)
  const headers = await credentials(request, owner, fixturePassword)
  const accessionsReplay = await request.post(`${accessions}/import`, {
    headers: { ...headers, 'Content-Type': 'text/csv', 'Idempotency-Key': basicReplay.key }, data: basicReplay.csv,
  })
  expect(accessionsReplay.status()).toBe(201)
  expect(await accessionsReplay.json()).toEqual(basicReplay.receipt)
  const recovered = await request.post(`${accessions}/passports/import`, {
    params: { mode: 'enrich' }, headers: { ...headers, 'Content-Type': 'text/csv', 'Idempotency-Key': replay.key }, data: replay.csv,
  })
  expect(recovered.status()).toBe(201)
  expect(await recovered.json()).toEqual(replay.receipt)
  expect(recoverySnapshot(fixture)).toEqual(fixture.snapshot)
  const readerHeaders = await credentials(request, readOnly, fixturePassword)
  const native = await request.get(`${accessions}/${accessionId}/passport`, { headers: readerHeaders })
  expect(native.ok()).toBeTruthy()
  expect(await native.json()).toMatchObject({
    accession_id: accessionId, number: first, germplasm_pui: enrichedPui, ...optionalPassport,
    creation: fixture.passportCreation,
  })
  const brapi = await request.get(`/brapi/v2/germplasm/${accessionId}`, { headers: readerHeaders })
  expect(brapi.ok()).toBeTruthy()
  expectBrApiPassport((await brapi.json()).result, accessionId, first, enrichedPui)
  const foreignHeaders = await credentials(request, outsider, fixturePassword)
  expect((await request.get(`${accessions}/${accessionId}/passport`, { headers: foreignHeaders })).status()).toBe(404)
  expect((await request.get(`/brapi/v2/germplasm/${accessionId}`, { headers: foreignHeaders })).status()).toBe(404)
  const foreignBatch = await request.get(`${accessions}/catalog`, {
    headers: foreignHeaders, params: { import_batch_id: fixture.batchExport.batchId },
  })
  expect(foreignBatch.status()).toBe(200)
  expect(await foreignBatch.json()).toMatchObject({ data: [], pagination: { total: 0 } })
  expect(postgres(`SELECT current_user='aum_runtime' AND NOT rolsuper AND NOT rolbypassrls
    FROM pg_roles WHERE rolname=current_user;
    SELECT count(*) FROM pg_class WHERE relrowsecurity AND relforcerowsecurity AND oid IN
      ('accession_csv_imports'::regclass, 'accession_passport_imports'::regclass, 'accession_passport_exports'::regclass,
       'accession_passport_reads'::regclass);
    SELECT count(*) FROM unnest(ARRAY['accession_csv_imports','accession_passport_imports','accession_passport_exports',
      'accession_passport_reads']) AS receipts(table_name)
      WHERE has_table_privilege(table_name, 'SELECT') AND has_table_privilege(table_name, 'INSERT')
        AND NOT has_any_column_privilege(table_name, 'UPDATE')
        AND NOT has_table_privilege(table_name, 'DELETE,TRUNCATE');
    SELECT count(*) FROM accession_csv_imports;
    BEGIN; SET LOCAL app.current_tenant='${otherTenant}';
    SELECT count(*) FROM accession_passport_exports WHERE id='${fixture.exportId}'; ROLLBACK;`))
    .toBe('t\n4\n4\n0\n0')
  const download = await request.get(`${accessions}/passports/export`, { headers: readerHeaders })
  expect(download.ok()).toBeTruthy()
  const original = await readFile(csvPath)
  expect(await download.body()).toEqual(original)
  expect(download.headers()['x-passport-export-sha256']).toBe(createHash('sha256').update(original).digest('hex'))
  await signIn(page, readOnly, fixturePassword)
  await page.goto(`/seed-bank/accessions/${fixture.batchExport.accessionIds[0]}`)
  const batchCreation = page.getByRole('region', { name: 'Passport creation' })
  await expect(batchCreation).toContainText(fixture.batchExport.batchId)
  await batchCreation.getByRole('link', { name: 'Review imported accessions' }).click()
  const restoredLinks = page.getByRole('table').getByRole('link')
  await expect(restoredLinks).toHaveCount(fixture.batchExport.accessionIds.length)
  for (const [index, id] of fixture.batchExport.accessionIds.entries()) {
    await expect(restoredLinks.nth(index)).toHaveAttribute('href', `/seed-bank/accessions/${id}?import_batch_id=${fixture.batchExport.batchId}`)
  }
  await page.screenshot({ path: info.outputPath('passport-batch-catalog-recovered.png'), animations: 'disabled' })
  await compareImportPage(page, fixture.batchExport.accessionIds, fixture.tenant, readOnly,
    info.outputPath('batch-brapi-comparison-recovered.png'))
  await page.goto(`/seed-bank/accessions/${fixture.batchExport.accessionIds[0]}`)
  const batchResponse = page.waitForResponse(response =>
    new URL(response.url()).pathname === `${accessions}/passports/imports/${fixture.batchExport.batchId}/export`,
  )
  const batchDownload = page.waitForEvent('download')
  await batchCreation.getByRole('button', { name: 'Export imported passports', exact: true }).click()
  const batchExport = await batchResponse
  expect(batchExport.status()).toBe(200)
  const originalBatch = await readFile(fixture.batchExport.csvPath)
  expect(await readFile(await (await batchDownload).path())).toEqual(originalBatch)
  expect(batchExport.headers()['x-passport-export-sha256']).toBe(createHash('sha256').update(originalBatch).digest('hex'))
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
    SELECT array_to_string(e.accession_ids,','), e.actor_subject=u.id::text FROM accession_passport_exports e
    CROSS JOIN users u WHERE e.id='${batchExport.headers()['x-passport-export-id']}' AND u.email='${readOnly}';
    ROLLBACK;`)).toBe(`${fixture.batchExport.accessionIds.join(',')}|t`)
  const browserRead = page.waitForResponse(response =>
    new URL(response.url()).pathname === `${accessions}/${accessionId}/passport` && response.request().method() === 'GET',
  )
  await page.goto(`/seed-bank/accessions/${accessionId}`)
  await expect(page.getByRole('heading', { name: first, exact: true })).toBeVisible()
  await expect(page.getByText(enrichedPui, { exact: true })).toBeVisible()
  await expect(page.getByText(optionalPassport.external_reference_id, { exact: true })).toBeVisible()
  const creation = page.getByRole('region', { name: 'Passport creation' })
  await expect(creation.getByText(fixture.passportCreation.actor_subject, { exact: true })).toBeVisible()
  await expect(creation.getByText(fixture.passportCreation.source_sha256, { exact: true })).toBeVisible()
  await expect(creation.locator('time')).toHaveAttribute('datetime', fixture.passportCreation.recorded_at)
  checkReadReceipt((await browserRead).headers()['x-passport-read-id'], fixture.tenant, readOnly, 'seed_bank_detail', [accessionId])
  await page.getByRole('button', { name: 'Show status history' }).click()
  const lifecycle = page.getByRole('list', { name: 'Status history, newest first' })
  const events = lifecycle.getByRole('listitem')
  await expect(events).toHaveCount(2)
  await expect(events.first()).toContainText('Synthetic accession returned to active status')
  await expect(events.first()).toContainText(postgres(`SELECT id FROM users WHERE email='${owner}'`))
  await expect(events.last()).toContainText('Synthetic retirement after passport review')
  await expect(lifecycle.locator('time')).toHaveCount(2)
  await lifecycle.screenshot({ path: info.outputPath('accession-history.png'), animations: 'disabled' })
  await page.getByRole('button', { name: 'Hide status history' }).click()
  await creation.scrollIntoViewIfNeeded()
  await page.screenshot({ path: info.outputPath('seed-bank-recovered-accession.png'), animations: 'disabled' })
  await verifySourceCsv(page, replay.csv, info.outputPath('source-csv-match-restored.png'))
  await compareSavedPassport(page, accessionId, fixture.tenant, readOnly, info.outputPath('passport-comparison-recovered.png'))
  if (postgres('SELECT current_database()') === 'aum_seedbank_pilot_passport_restore') {
    const panel = page.getByRole('region', { name: 'BrAPI comparison' })
    const count = () => postgres(`BEGIN; SET LOCAL app.current_tenant='${fixture.tenant}';
      SELECT count(*) FROM accession_passport_reads; ROLLBACK;`)
    const before = count()
    const grant = postgres(`DELETE FROM membership_permissions p USING users u, memberships m
      WHERE p.membership_id=m.id AND m.user_id=u.id AND u.email='${readOnly}'
        AND p.permission='germplasm:accession:read' RETURNING p.membership_id;`)
    expect(grant).toMatch(/^[a-f0-9-]{36}$/)
    try {
      await panel.getByRole('button', { name: 'Compare with BrAPI' }).click()
      await expect(page.getByRole('alert')).toContainText('Access to these accession records was denied')
      await expect(panel).toHaveCount(0)
      await expect(page.getByRole('table', { name: 'Compared passport fields' })).toHaveCount(0)
      await expect(page.getByText(enrichedPui, { exact: true })).toHaveCount(0)
      await expect(creation).toHaveCount(0)
      await expect(page.getByRole('button', { name: 'Export imported passports' })).toHaveCount(0)
      expect(count()).toBe(before)
    } finally {
      postgres(`INSERT INTO membership_permissions (membership_id, permission) VALUES ('${grant}', 'germplasm:accession:read')`)
    }
    const reread = page.waitForResponse(response =>
      new URL(response.url()).pathname === `${accessions}/${accessionId}/passport` && response.request().method() === 'GET')
    await page.getByRole('button', { name: 'Check access again' }).click()
    await expect(page.getByText(enrichedPui, { exact: true })).toBeVisible()
    checkReadReceipt((await reread).headers()['x-passport-read-id'], fixture.tenant, readOnly, 'seed_bank_detail', [accessionId])
  }
  const legacyRead = await request.get(`${accessions}/${fixture.unkeyedAccessionId}/passport`, { headers: foreignHeaders })
  expect(legacyRead.status()).toBe(200)
  expect((await legacyRead.json()).creation).not.toHaveProperty('source_sha256')
})
