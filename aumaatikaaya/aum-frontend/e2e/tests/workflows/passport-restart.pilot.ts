import { createHash, randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { expect, test, type APIRequestContext, type Page, type TestInfo } from '@playwright/test'
import { checkReadReceipt, credentials, postgres, signIn } from '../../helpers/seedbank-fixture'

const accessions = '/api/v2/seed-bank/accessions'
const passports = accessions + '/passports'
const germplasm = '/brapi/v2/germplasm'
const header = 'number,name,common_crop_name,germplasm_pui,genus,species,country_of_origin_code,external_reference_source,external_reference_id\n'
const register = header +
  '0007,"Rice, pilot",Rice,https://example.test/germplasm/0007,Oryza,sativa,IND,fixture.catalog,000R\n' +
  '0008,,Barley,https://example.test/germplasm/0008,Hordeum,vulgare,,,\n'
const enrich = header + '0007,,Rice,https://example.test/germplasm/0007,Oryza,sativa,IND,fixture.catalog,000R\n'

// Independent expectations for the two files in the Slice 02 plan. No values
// come from the preview, the export or the production mapping implementation.
const rice = {
  number: '0007', name: 'Rice, pilot', common_crop_name: 'Rice', germplasm_pui: 'https://example.test/germplasm/0007',
  genus: 'Oryza', species: 'sativa', country_of_origin_code: 'IND',
  external_reference_source: 'fixture.catalog', external_reference_id: '000R',
}
const barley = {
  number: '0008', name: null, common_crop_name: 'Barley', germplasm_pui: 'https://example.test/germplasm/0008',
  genus: 'Hordeum', species: 'vulgare',
}
const retained = { ...rice, name: 'Rice collection' }
const sha = (data: string | Buffer) => createHash('sha256').update(data).digest('hex')
const password = process.env.SEEDBANK_PILOT_TEST_PASSWORD!
const stateFile = process.env.SEEDBANK_PILOT_RESTART_STATE!
const compatibility = process.env.SEEDBANK_REVIEW_API
const optional = ['genus', 'species', 'countryOfOriginCode', 'externalReferences']
const uuid = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/
type Auth = { Authorization: string }
type Person = { email: string; tenant: string }
type Import = { batch: string; key: string; digest: string }
type Linked = {
  accession: string; plot: string; study: string; lot: string; registration: string
}
type Fixture = {
  steward: Person; reader: Person; registrar: Person; recipient: Person
  links: Linked; original: Import; imported: Import; copied: Import
  sourceIds: string[]; copiedIds: string[]; exportId: string; csv: string
}

function sql(tenant: string, query: string) {
  expect(tenant).toMatch(uuid)
  return postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}'; ${query} ROLLBACK;`)
}

function scopedSnapshot(tenant: string) {
  return JSON.parse(sql(tenant, `SELECT jsonb_build_object(
    'accessions', (SELECT jsonb_agg(to_jsonb(a) ORDER BY a.id) FROM accessions a),
    'passports', (SELECT jsonb_agg(to_jsonb(p) ORDER BY p.accession_id) FROM accession_passports p),
    'batches', (SELECT jsonb_agg(to_jsonb(b) ORDER BY b.id) FROM accession_passport_imports b),
    'links', (SELECT jsonb_build_object(
      'lots', (SELECT jsonb_agg(to_jsonb(l)) FROM seed_lots l),
      'receipts', (SELECT jsonb_agg(to_jsonb(r)) FROM seed_lot_registrations r),
      'stock', (SELECT count(*) FROM seedbank_lot_movements),
      'plots', (SELECT jsonb_agg(to_jsonb(p)) FROM observation_units p),
      'observations', (SELECT count(*) FROM observations)
    ))
  );`))
}

test.beforeEach(async ({ baseURL }) => {
  expect(baseURL).toMatch(/^http:\/\/127\.0\.0\.1:\d+$/)
  if (compatibility) expect(compatibility).toMatch(/^http:\/\/127\.0\.0\.1:\d+$/)
  expect(stateFile).toMatch(/^\/tmp\/aum-brapi-profile\.[a-zA-Z0-9]+\/restart\.json$/)
  expect(password).toBeTruthy()
  expect(process.env.AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS).toBe('')
  expect(process.env.SEEDBANK_PILOT_PASSPORT_PROFILE).toBe('1')
  expect(postgres(`SELECT current_user='aum_runtime' AND NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname=current_user;
    SELECT count(*), bool_and(relrowsecurity AND relforcerowsecurity AND row_security_active(oid))
      FROM pg_class WHERE relnamespace='public'::regnamespace AND relname IN
        ('accessions','accession_passports','accession_passport_imports','accession_passport_reads','accession_passport_exports');
    SELECT count(*), bool_and(has_table_privilege(oid,'SELECT') AND has_table_privilege(oid,'INSERT')
      AND NOT has_any_column_privilege(oid,'UPDATE') AND NOT has_table_privilege(oid,'DELETE,TRUNCATE'))
      FROM pg_class WHERE relnamespace='public'::regnamespace AND relname IN
        ('accession_passports','accession_passport_imports','accession_passport_reads','accession_passport_exports');
    SELECT count(*) FROM accessions;`)).toBe('t\n5|t\n4|t\n0')
})

async function member(request: APIRequestContext, tenant: string = randomUUID(), role: 'editor' | 'reader' | 'absent' = 'editor') {
  expect(tenant).toMatch(uuid)
  const email = `passport-${randomUUID()}@example.test`
  const created = await request.post('/api/auth/register', { data: { email, password, name: 'Synthetic passport test' } })
  expect(created.ok()).toBe(true)
  if (role !== 'absent') {
    const grants = role === 'reader' ? "('germplasm:accession:read')" : "('germplasm:accession:read'),('germplasm:accession:write')"
    postgres(`BEGIN;
      INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
      VALUES ('${tenant}', 'Synthetic Seed Bank', 'local', '${tenant}', '${tenant}', 'active') ON CONFLICT (id) DO NOTHING;
      WITH membership AS (
        INSERT INTO memberships (id, user_id, organization_id, role, status)
        SELECT gen_random_uuid(), id, '${tenant}', 'member', 'active' FROM users WHERE email='${email}' RETURNING id
      ) INSERT INTO membership_permissions (membership_id, permission)
        SELECT id, permission FROM membership CROSS JOIN (VALUES ${grants}) grants(permission);
      COMMIT;`)
  }
  return { email, tenant }
}

async function linkStudyAndLot(request: APIRequestContext, steward: Person): Promise<Linked> {
  const headers = await credentials(request, steward.email, password)
  const basic = await request.post(accessions + '/import', {
    headers: { ...headers, 'Content-Type': 'text/csv', 'Idempotency-Key': randomUUID() },
    data: 'number,name\n0007,Rice collection\n',
  })
  expect(basic.status()).toBe(201)
  const accession = sql(steward.tenant, "SELECT id FROM accessions WHERE number='0007';")
  expect(accession).toMatch(uuid)
  const create = async (path: string, data: object) => {
    const response = await request.post('/api/v2/' + path, { data, headers })
    expect(response.ok(), path).toBe(true)
    const { id } = await response.json()
    expect(id).toMatch(uuid)
    return id as string
  }
  const trial = await create('core/trials', { name: 'Passport trial', active: true })
  const study = await create('core/studies', { name: 'Passport study', trial_id: trial })
  const plot = await create('phenotyping/observation-units', { name: 'Linked plot', study_id: study, accession_id: accession })
  const registration = randomUUID()
  const lot = await request.post('/api/v2/germplasm/seed-lots/registrations', {
    headers, data: { request_id: registration, accession_id: accession, lot_number: 'Linked research batch', reason: 'Synthetic provenance' },
  })
  expect(lot.status()).toBe(201)
  const { lot_id } = await lot.json()
  expect(lot_id).toMatch(uuid)
  return { accession, study, plot, lot: lot_id, registration }
}

async function reviewedImport(page: Page, actor: Person, csv: string, target?: string, rows = [rice, barley]): Promise<Import> {
  const mode = target ? 'enrich' : 'register'
  const before = scopedSnapshot(actor.tenant)
  await signIn(page, actor.email, password)
  await page.goto('/seed-bank/accessions/import')
  await page.getByLabel('Import mode').selectOption(mode)
  await page.getByLabel('Accession CSV').setInputFiles({ name: 'synthetic.csv', mimeType: 'text/csv', buffer: Buffer.from(csv) })
  const check = page.waitForResponse(r => new URL(r.url()).pathname === passports + '/preview')
  await page.getByRole('button', { name: 'Check CSV' }).click()
  const preview = await check
  expect(preview.status()).toBe(200)
  const { valid, records, visibility, targets, review_sha256: review } = await preview.json()
  expect(valid).toBe(target ? 1 : 2)
  expect(records).toEqual(target ? [{ ...rice, name: null, record: 2 }]
    : rows.map((row, i) => ({ ...row, record: i + 2 })))
  expect(visibility).toEqual({ profile: 'passport', optional_fields: [], source_sha256: sha(csv) })
  expect(review).toMatch(/^[a-f0-9]{64}$/)
  if (target) {
    expect(targets).toEqual([{ record: 2, accession_id: target, number: '0007', name: 'Rice collection', lifecycle_status: 'active' }])
    const panel = page.getByRole('region', { name: 'Review validated records' })
    await expect(panel.getByText('Rice collection', { exact: true })).toBeVisible()
    await expect(panel.getByText(target, { exact: true })).toBeVisible()
  }
  const fields = page.getByRole('region', { name: 'BrAPI field review' })
  await expect(fields).toContainText(sha(csv))
  for (const name of optional) {
    await expect(fields.getByRole('row').filter({ hasText: name })).toContainText('Withheld')
  }
  await expect(fields).toContainText('fixture.catalog (1)')
  expect(scopedSnapshot(actor.tenant)).toEqual(before)
  const submitted = page.waitForResponse(r => new URL(r.url()).pathname.startsWith(passports + '/import'))
  await page.getByRole('button', { name: 'Import CSV', exact: true }).click()
  const response = await submitted
  expect(response.status()).toBe(201)
  expect(new URL(response.url()).pathname + new URL(response.url()).search).toBe(passports + '/import/reviewed?mode=' + mode)
  expect(response.request().postDataBuffer()).toEqual(Buffer.from(csv))
  expect(await response.request().headerValue('x-passport-review')).toBe(review)
  const key = await response.request().headerValue('idempotency-key')
  expect(key).toMatch(uuid)
  expect(key).not.toBe('00000000-0000-0000-0000-000000000000')
  const { imported, batch_id: batch } = await response.json()
  expect(imported).toBe(valid)
  expect(batch).toMatch(uuid)
  await expect(page.getByRole('status')).toContainText(batch)
  const after = scopedSnapshot(actor.tenant)
  expect(after.links).toEqual(before.links)
  if (target) expect(after.accessions).toEqual(before.accessions)
  return { batch, key: key!, digest: sha(csv) }
}

type Row = typeof rice | typeof barley

function checkStored(actor: Person, imported: Import, rows: Row[]): string[] {
  const snapshot = scopedSnapshot(actor.tenant)
  expect(snapshot.accessions).toHaveLength(rows.length)
  expect(snapshot.passports).toHaveLength(rows.length)
  expect(snapshot.batches).toHaveLength(1)
  expect(sql(actor.tenant, `SELECT i.id, i.mode, i.record_count, i.actor_issuer, i.actor_subject=u.id::text,
    i.request_id, encode(i.source_sha256,'hex'), i.recorded_at <= clock_timestamp()
    FROM accession_passport_imports i CROSS JOIN users u WHERE u.email='${actor.email}';`))
    .toBe(`${imported.batch}|${rows.length === 1 ? 'enrich' : 'register'}|${rows.length}|local|t|${imported.key}|${imported.digest}|t`)
  // Compare all nine fields including NULL vs empty. Database UUID order
  // governs export order, which can differ from the input record order.
  const stored: (Row & { id: string })[] = JSON.parse(sql(actor.tenant, `
    SELECT jsonb_agg(jsonb_strip_nulls(to_jsonb(p) - 'tenant_id' - 'accession_id' - 'batch_id') ||
      jsonb_build_object('id',a.id,'number',a.number,'name',a.name) ORDER BY a.number)
    FROM accessions a JOIN accession_passports p ON (a.tenant_id,a.id)=(p.tenant_id,p.accession_id)
    WHERE p.batch_id='${imported.batch}';`))
  expect(stored).toEqual(rows.map(row => ({ ...row, id: expect.stringMatching(uuid) })))
  return stored.map(row => row.id)
}

async function discovery(request: APIRequestContext, headers: Auth, base = '') {
  const response = await request.get(base + '/brapi/v2/serverinfo', { headers })
  expect(response.status()).toBe(200)
  const { calls } = (await response.json()).result
  for (const service of ['germplasm', 'germplasm/{germplasmDbId}']) {
    const call = expect.objectContaining({ service, methods: expect.arrayContaining(['GET']), versions: ['2.1'] })
    if (base) expect(calls).not.toContainEqual(expect.objectContaining({ service }))
    else expect(calls).toContainEqual(call)
  }
}

async function verifyProjection(
  request: APIRequestContext, headers: Auth, actor: Person, id: string, row: Row, base = '',
) {
  const display = row.name ?? row.number
  const expected = {
    germplasmDbId: id, accessionNumber: row.number, defaultDisplayName: display,
    ...base ? { germplasmName: row.number }
      : { germplasmName: display, commonCropName: row.common_crop_name, germplasmPUI: row.germplasm_pui },
  }
  for (const list of [true, false]) {
    const path = base + germplasm + (list ? '?germplasmDbId=' : '/') + id
    const response = await request.get(path, { headers })
    expect(response.status(), path).toBe(200)
    const { result } = await response.json()
    expect(list ? result.data : result).toEqual(list ? [expected] : expected)
    const receipt = response.headers()['x-passport-read-id']
    if (base) expect(receipt).toBeUndefined()
    else checkReadReceipt(receipt, actor.tenant, actor.email, list ? 'brapi_list' : 'brapi_detail', [id])
  }
}

async function verifyRecords(
  request: APIRequestContext, actor: Person, batch: Import, expected: Row[], ids: string[], reader = actor,
) {
  expect(checkStored(actor, batch, expected)).toEqual(ids)
  const headers = await credentials(request, reader.email, password)
  const writer = sql(actor.tenant, `SELECT id FROM users WHERE email='${actor.email}';`)
  for (const [index, row] of expected.entries()) {
    const id = ids[index]
    const native = await request.get(`${accessions}/${id}/passport`, { headers })
    expect(native.status()).toBe(200)
    const { creation, ...passport } = await native.json()
    expect(passport).toEqual({ ...row, accession_id: id })
    expect(creation).toEqual({
      actor_subject: writer, actor_issuer: 'local', source_sha256: batch.digest, batch_id: batch.batch,
      mode: expected.length === 1 ? 'enrich' : 'register', recorded_at: expect.any(String),
    })
    expect(Date.parse(creation.recorded_at)).toBe(Date.parse(scopedSnapshot(actor.tenant).batches[0].recorded_at))
    checkReadReceipt(native.headers()['x-passport-read-id'], reader.tenant, reader.email, 'seed_bank_detail', [id])
    await verifyProjection(request, headers, reader, id, row)
    if (compatibility) await verifyProjection(request, headers, reader, id, row, compatibility)
  }
}

function checkLinks(tenant: string, linked: Linked) {
  const { accession, study, plot, lot, registration } = linked
  expect(scopedSnapshot(tenant).links).toEqual({
    lots: [expect.objectContaining({ id: lot, accession_id: accession })],
    receipts: [expect.objectContaining({ request_id: registration, lot_id: lot, accession_id: accession })],
    stock: 0, observations: 0,
    plots: [expect.objectContaining({ id: plot, study_id: study, accession_id: accession })],
  })
}

function checkExport(actor: Person, id: string, csv: string, ids: string[]) {
  expect(id).toMatch(uuid)
  expect(sql(actor.tenant, `SELECT e.id, array_to_string(e.accession_ids,','), e.csv_sha256,
    e.actor_issuer, e.actor_subject=u.id::text, e.recorded_at <= clock_timestamp()
    FROM accession_passport_exports e CROSS JOIN users u WHERE e.id='${id}' AND u.email='${actor.email}';`))
    .toBe(`${id}|${[...ids].sort().join(',')}|${sha(csv)}|local|t|t`)
}

function audit(tenant: string) {
  return JSON.parse(sql(tenant, `SELECT jsonb_build_object(
    'reads', (SELECT coalesce(jsonb_agg(to_jsonb(r) ORDER BY r.id),'[]') FROM accession_passport_reads r),
    'exports', (SELECT coalesce(jsonb_agg(to_jsonb(e) ORDER BY e.id),'[]') FROM accession_passport_exports e)
  );`))
}

async function checkDenials(request: APIRequestContext, reader: Person, foreign: Person, id: string, batch: Import) {
  const headers = await credentials(request, reader.email, password)
  const other = await credentials(request, foreign.email, password)
  const absent = await member(request, undefined, 'absent')
  const noMembership = await credentials(request, absent.email, password)
  const snapshots = () => [reader, foreign].map(({ tenant }) => [scopedSnapshot(tenant), audit(tenant)])
  const before = snapshots()
  for (const path of [`${accessions}/${id}/passport`, `${germplasm}/${id}`, `${passports}/imports/${batch.batch}/export`]) {
    expect((await request.get(path)).status()).toBe(401)
    expect((await request.get(path, { headers: noMembership })).status()).toBe(403)
    expect((await request.get(path, { headers: other })).status()).toBe(404)
    const head = await request.head(path, { headers })
    expect(head.status()).toBe(200)
    expect(head.headers()['x-passport-read-id']).toBeUndefined()
    expect(head.headers()['x-passport-export-id']).toBeUndefined()
  }
  const empty = await request.get(germplasm, { headers: other, params: { germplasmDbId: id } })
  expect((await empty.json()).result.data).toEqual([])
  expect(empty.headers()['x-passport-read-id']).toBeUndefined()
  const denied = await request.post(passports + '/import?mode=register', {
    headers: { ...headers, 'Content-Type': 'text/csv', 'Idempotency-Key': randomUUID() }, data: register,
  })
  expect(denied.status()).toBe(403)
  expect(snapshots()).toEqual(before)
}

async function verifyFixture(request: APIRequestContext, page: Page, fixture: Fixture, info: TestInfo) {
  const { steward, reader, registrar, recipient, links, original, imported, copied, sourceIds, copiedIds, csv, exportId } = fixture
  const headers = await credentials(request, reader.email, password)
  await discovery(request, headers)
  await verifyRecords(request, steward, original, [retained], [links.accession], reader)
  await verifyRecords(request, registrar, imported, [rice, barley], sourceIds)
  await verifyRecords(request, recipient, copied, [rice, barley], copiedIds)
  checkExport(registrar, exportId, csv, sourceIds)
  checkLinks(steward.tenant, links)
  const plot = await request.get(`/brapi/v2/observationunits/${links.plot}`, { headers })
  expect(plot.status()).toBe(200)
  expect((await plot.json()).result).toMatchObject({
    studyDbId: links.study, observationUnitDbId: links.plot, germplasmDbId: links.accession,
  })
  const lot = await request.get(`/api/v2/germplasm/seed-lots/${links.lot}/registration`, { headers })
  expect(lot.status()).toBe(200)
  expect(await lot.json()).toMatchObject({ accession_id: links.accession, request_id: links.registration, lot_id: links.lot })
  const exported = await request.get(`${passports}/imports/${imported.batch}/export`, {
    headers: await credentials(request, registrar.email, password),
  })
  expect(exported.status()).toBe(200)
  expect(await exported.body()).toEqual(Buffer.from(csv))
  expect(exported.headers()['x-passport-export-sha256']).toBe(sha(csv))
  expect(exported.headers()['x-passport-export-id']).not.toBe(exportId)
  checkExport(registrar, exported.headers()['x-passport-export-id'], csv, sourceIds)

  await signIn(page, reader.email, password)
  await page.goto(`/seed-bank/accessions/${links.accession}`)
  await expect(page.getByText('Rice collection', { exact: true })).toBeVisible()
  const panel = page.getByRole('region', { name: 'BrAPI comparison' })
  await panel.getByRole('button', { name: 'Compare with BrAPI' }).click()
  await expect(panel.getByRole('status')).toContainText('Passport response · All returned values match')
  for (const name of optional) {
    await expect(panel.getByRole('row').filter({ hasText: name })).toContainText('Not returned')
  }
  await expect(panel.getByText('Not returned', { exact: true })).toHaveCount(4)
  await expect(panel).toContainText('000R')
  await page.setViewportSize({ width: 1280, height: 1280 })
  await panel.screenshot({
    path: info.outputPath('core-comparison.png'), animations: 'disabled',
    mask: [panel.locator('dd'), panel.getByRole('row').filter({ hasText: 'germplasmDbId' }).getByRole('cell')],
  })
  await page.goto('/seed-bank/accessions')
  await expect(page.getByRole('link', { name: '0007', exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Import CSV' })).toHaveCount(0)
  await page.goto('/seed-bank/accessions/import')
  await expect(page.getByRole('alert')).toBeVisible()
  await expect(page.getByLabel('Accession CSV')).toHaveCount(0)
}

function snapshots(fixture: Fixture) {
  return [fixture.steward, fixture.registrar, fixture.recipient].map(({ tenant }) => ({
    stored: scopedSnapshot(tenant), receipts: audit(tenant),
  }))
}

const originalDb = 'aum_seedbank_pilot_passport_profile'
const restoredDb = 'aum_seedbank_pilot_passport_restore'
const boot = () => postgres('SELECT pg_postmaster_start_time();')

test('review both passport files, withhold optional fields and copy the exact export to an empty organization', async ({
  request, page, browser, baseURL,
}, info) => {
  test.setTimeout(240_000)
  expect(postgres('SELECT current_database();')).toBe(originalDb)
  expect(compatibility).toBeTruthy()
  const steward = await member(request)
  const reader = await member(request, steward.tenant, 'reader')
  const registrar = await member(request)
  const recipient = await member(request)
  const links = await linkStudyAndLot(request, steward)
  checkLinks(steward.tenant, links)
  const headers = await credentials(request, reader.email, password)
  await discovery(request, headers, compatibility)
  await verifyProjection(request, headers, reader, links.accession, retained, compatibility)
  expect((await request.get(`${germplasm}/${links.accession}`, { headers })).status()).toBe(404)
  expect((await (await request.get(germplasm, { headers })).json()).result.data).toEqual([])
  expect(audit(steward.tenant)).toEqual({ reads: [], exports: [] })

  const source = await browser.newPage({ baseURL })
  const imported = await reviewedImport(source, registrar, register)
  const sourceIds = checkStored(registrar, imported, [rice, barley])
  const download = source.waitForEvent('download')
  const exportRequest = source.waitForResponse(r => new URL(r.url()).pathname === `${passports}/imports/${imported.batch}/export`)
  await source.getByRole('button', { name: 'Export imported passports' }).click()
  const csv = await readFile(await (await download).path(), 'utf8')
  const exported = (await exportRequest).headers()
  expect(exported['x-passport-export-sha256']).toBe(sha(csv))
  expect(csv).toContain('number:aum-text-v1')
  expect(csv).toContain('"text:000R"')
  const exportId = exported['x-passport-export-id']
  checkExport(registrar, exportId, csv, sourceIds)
  await source.close()

  const target = await browser.newPage({ baseURL })
  const original = await reviewedImport(target, steward, enrich, links.accession)
  await target.close()
  await checkDenials(request, reader, registrar, links.accession, original)

  const destination = await browser.newPage({ baseURL })
  expect(scopedSnapshot(recipient.tenant).accessions).toBeNull()
  const exportRows = sourceIds[0] < sourceIds[1] ? [rice, barley] : [barley, rice]
  const copied = await reviewedImport(destination, recipient, csv, undefined, exportRows)
  await destination.close()
  const copiedIds = checkStored(recipient, copied, [rice, barley])
  expect(new Set([...sourceIds, ...copiedIds, links.accession]).size).toBe(5)

  const fixture = { steward, reader, registrar, recipient, links, original, imported, copied, sourceIds, copiedIds, exportId, csv }
  await verifyFixture(request, page, fixture, info)
  await writeFile(stateFile, JSON.stringify({ fixture, saved: snapshots(fixture), boot: boot() }), { mode: 0o600 })
})

test('retain original accession, lot, plot, field values and audit history after API restart or isolated restore', async ({
  request, page,
}, info) => {
  const state: { fixture: Fixture; saved: ReturnType<typeof snapshots>; boot: string } = JSON.parse(await readFile(stateFile, 'utf8'))
  expect(boot()).not.toBe(state.boot)
  const database = postgres('SELECT current_database();')
  const restored = database === restoredDb
  expect(database).toBe(info.project.outputDir.endsWith('-restore') ? restoredDb : originalDb)
  expect(postgres(`SELECT datallowconn FROM pg_database WHERE datname='${originalDb}';`)).toBe(restored ? 'f' : 't')
  expect(snapshots(state.fixture)).toEqual(state.saved)
  await verifyFixture(request, page, state.fixture, info)
  const current = snapshots(state.fixture)
  for (const [i, prior] of state.saved.entries()) {
    expect(current[i].stored).toEqual(prior.stored)
    expect(current[i].receipts.reads).toEqual(expect.arrayContaining(prior.receipts.reads))
    expect(current[i].receipts.reads.length).toBeGreaterThan(prior.receipts.reads.length)
    expect(current[i].receipts.exports).toEqual(expect.arrayContaining(prior.receipts.exports))
  }
  // The backup is taken after the restart checks, including their receipts.
  if (!restored) await writeFile(stateFile, JSON.stringify({ ...state, saved: current }))
})
