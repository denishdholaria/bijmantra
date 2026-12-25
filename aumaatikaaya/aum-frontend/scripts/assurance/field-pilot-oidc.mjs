import assert from 'node:assert/strict'
import { createHash, generateKeyPairSync, randomUUID, sign } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { basename } from 'node:path'

// Rehearse production-mode API verification on the restored synthetic pilot.
// The loopback issuer serves discovery and JWKS only. No test auth enters the application.
const [stateFile, port] = process.argv.slice(2)
const { PILOT_API_BINARY, PILOT_PG_SOCKET, PGPORT, DATABASE_URL, WORKER_DATABASE_URL } = process.env
const database = 'aum_breeding_isolation_exchange_restore'
assert.match(basename(PILOT_PG_SOCKET), /^aum-assurance-field\.[a-zA-Z0-9]+$/)
assert.match(port, /^[0-9]{1,5}$/)
for (const [connection, user] of [[DATABASE_URL, 'aum_runtime'], [WORKER_DATABASE_URL, 'aum_worker']]) {
  const url = new URL(connection)
  assert.equal(url.protocol, 'postgresql:')
  assert.equal(url.hostname, '127.0.0.1')
  assert.equal(url.port, PGPORT)
  assert.equal(url.pathname, '/' + database)
  assert.equal(url.username, user)
}

const state = JSON.parse(await readFile(stateFile, 'utf8'))
const linked = state.linkedPilot
assert.equal(state.observations.length, 4)
assert.equal(linked.wells.length, 2)
const base = 'http://127.0.0.1:' + port
const audience = 'aum-plant-sciences-rehearsal'
const tenantClaim = 'tenant_id'
const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
const kid = randomUUID()
const jwk = { ...publicKey.export({ format: 'jwk' }), kid, alg: 'RS256', use: 'sig' }
let discoveryReads = 0
let keyReads = 0
const provider = Bun.serve({
  hostname: '127.0.0.1',
  port: 0,
  fetch(request, server) {
    const issuer = 'http://127.0.0.1:' + server.port
    switch (new URL(request.url).pathname) {
      case '/.well-known/openid-configuration':
        discoveryReads += 1
        return Response.json({ issuer, jwks_uri: issuer + '/jwks' })
      case '/jwks':
        keyReads += 1
        return Response.json({ keys: [jwk] })
      default:
        return new Response(null, { status: 404 })
    }
  },
})
const issuer = 'http://127.0.0.1:' + provider.port

function bindFixtureIdentities() {
  // Only the disposable restore is modified. Preserve the fixture's user,
  // organization and domain IDs along with their existing memberships.
  const result = Bun.spawnSync([
    'psql', '-XqAt', '-h', PILOT_PG_SOCKET, '-p', PGPORT, '-U', 'bootstrap', '-d', database,
    '-v', 'ON_ERROR_STOP=1', '-v', 'issuer=' + issuer, '-v', 'editor=' + state.recorder,
    '-v', 'reviewer=' + state.reviewer, '-v', 'outsider=' + linked.outsider,
  ], {
    stdin: Buffer.from(`
BEGIN;
UPDATE organizations o SET external_issuer = :'issuer'
WHERE o.external_issuer = 'local' AND EXISTS (
   SELECT FROM memberships m JOIN users u ON u.id = m.user_id
   WHERE m.organization_id = o.id AND u.email IN (:'editor', :'reviewer', :'outsider')
);
UPDATE users SET external_issuer = :'issuer', external_subject = id::text
WHERE external_issuer IS NULL AND email IN (:'editor', :'reviewer', :'outsider');
DELETE FROM membership_permissions p USING memberships m, users u
WHERE p.membership_id = m.id AND m.user_id = u.id AND u.email = :'reviewer'
  AND u.external_issuer = :'issuer' AND p.permission = 'germplasm:accession:write';
SELECT json_object_agg(u.email, json_build_object('subject', u.external_subject,
    'organization', o.external_org_id, 'tenant', o.tenant_id))
FROM users u JOIN memberships m ON m.user_id = u.id JOIN organizations o ON o.id = m.organization_id
WHERE u.external_issuer = :'issuer' AND o.external_issuer = :'issuer';
COMMIT;
`),
  })
  assert.equal(result.exitCode, 0, 'Bind OIDC identities in the disposable restore')
  const identities = JSON.parse(result.stdout.toString())
  assert.equal(Object.keys(identities).length, 3)
  assert.equal(identities[state.recorder].organization, identities[state.reviewer].organization)
  assert.notEqual(identities[state.recorder].organization, identities[linked.outsider].organization)
  return identities
}

function accessToken(email, identity, aud = audience) {
  const issuedAt = Math.floor(Date.now() / 1000)
  const claims = {
    iss: issuer, aud, sub: identity.subject, email, [tenantClaim]: identity.organization,
    iat: issuedAt, exp: issuedAt + 300,
  }
  const segments = [{ alg: 'RS256', kid }, claims]
    .map((part) => Buffer.from(JSON.stringify(part)).toString('base64url')).join('.')
  return segments + '.' + sign('sha256', Buffer.from(segments), privateKey).toString('base64url')
}

async function requestResponse(path, { token, body, headers, method = 'GET', status = 200 } = {}) {
  const requestHeaders = new Headers(headers)
  if (token) requestHeaders.set('Authorization', 'Bearer ' + token)
  const response = await fetch(base + path, {
    method, body, headers: requestHeaders,
    redirect: 'error',
    signal: AbortSignal.timeout(10_000),
  })
  assert.equal(response.status, status, path)
  return response
}

async function request(path, { token, body, form, status = 200 } = {}) {
  const response = await requestResponse(path, {
    token, status, method: body || form ? 'POST' : 'GET',
    body: body ? JSON.stringify(body) : form,
    headers: body ? { 'Content-Type': 'application/json' } : undefined,
  })
  if (status === 200) return response.json()
}

let api
async function startApi() {
  api = Bun.spawn([PILOT_API_BINARY], {
    cwd: PILOT_PG_SOCKET,
    env: {
      AUM_ENV: 'production', AUM_AUTH_MODE: 'oidc', AUM_RUN_MIGRATIONS: 'false',
      AUM_BRAPI_GERMPLASM_PROFILE: '1', AUM_BIND_ADDR: '127.0.0.1:' + port,
      AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS: 'genus,countryOfOriginCode',
      BIJMANTRA_OIDC_ISSUER: issuer, BIJMANTRA_OIDC_AUDIENCE: audience,
      BIJMANTRA_OIDC_TENANT_CLAIM: tenantClaim, DATABASE_URL, WORKER_DATABASE_URL,
    },
    stdout: 'inherit',
    stderr: 'inherit',
  })
  for (let attempt = 0; attempt < 60 && api.exitCode === null; attempt++) {
    const ready = await fetch(base + '/health', { signal: AbortSignal.timeout(1_000) })
      .then(response => response.ok, () => false)
    if (ready) return
    await Bun.sleep(250)
  }
  throw new Error('The production-mode API did not become healthy')
}

async function stopApi() {
  if (!api) return
  if (api.exitCode === null) api.kill()
  await api.exited
  api = undefined
}

const brapi = '/brapi/v2/'
const measurement = state.observations[0]
const observation = brapi + 'observations/' + measurement.observationDbId
const nativeObservation = '/api/v2/phenotyping/observations/' + measurement.observationDbId
const corrections = nativeObservation + '/corrections'
const plotMeasurements = '/api/v2/phenotyping/observations?observation_unit_id=' + state.plots[0]

async function readWithReceipt(path, token, header = 'x-fieldbook-read-id') {
  const response = await fetch(base + path, {
    headers: { Authorization: 'Bearer ' + token },
    redirect: 'error',
    signal: AbortSignal.timeout(10_000),
  })
  assert.equal(response.status, 200)
  return { receipt: response.headers.get(header), payload: await response.json() }
}

function verifyReadReceipt(receipt, subject, revisions, source) {
  assert.match(receipt, /^[0-9a-f-]{36}$/)
  const result = Bun.spawnSync([
    'psql', '-XqAt', DATABASE_URL, '-v', 'ON_ERROR_STOP=1',
    '-v', 'tenant=' + state.tenant, '-v', 'receipt=' + receipt,
  ], { stdin: Buffer.from(`
BEGIN;
SET LOCAL app.current_tenant TO :'tenant';
SELECT json_build_object('issuer', actor_issuer, 'subject', actor_subject, 'source', source,
    'study', study_id, 'plot', plot_id, 'revisions', revisions)
FROM field_measurement_reads WHERE id = :'receipt'::uuid;
ROLLBACK;
`) })
  assert.equal(result.exitCode, 0, 'Read audit receipt from restored PostgreSQL')
  assert.deepEqual(JSON.parse(result.stdout.toString()), {
    issuer, subject, source, study: state.study, plot: state.plots[0], revisions,
  })
}

async function reconcile(token, value) {
  const collection = await request(brapi + 'observations?studyDbId=' + state.study, { token })
  const expected = [{ ...measurement, value }, ...state.observations.slice(1)]
  const sorted = items => items.toSorted((a, b) => a.observationDbId.localeCompare(b.observationDbId))
  assert.deepEqual(sorted(collection.result.data), sorted(expected))
  const { result: passport } = await request(brapi + 'germplasm/' + linked.accession, { token })
  assert.equal(passport.germplasmDbId, linked.accession)
  assert.equal(passport.germplasmPUI, linked.pui)
  const { result: plate } = await request(brapi + 'samples?plateDbId=' + linked.plate, { token })
  assert.equal(plate.data.length, linked.wells.length)
  for (const well of linked.wells) {
    const sample = plate.data.find(item => item.sampleDbId === well.sample)
    assert.equal(sample?.plateDbId, linked.plate)
    assert.equal(sample.germplasmDbId, linked.accession)
    assert.equal(sample.observationUnitDbId, well.plot)
    assert.equal(sample.well, well.well)
  }
}

function verifyPassportRead(receipt, subject, accession = linked.accession, source = 'brapi_detail') {
  assert.match(receipt, /^[0-9a-f-]{36}$/)
  const result = Bun.spawnSync([
    'psql', '-XqAt', DATABASE_URL, '-v', 'ON_ERROR_STOP=1',
    '-v', 'tenant=' + state.tenant, '-v', 'receipt=' + receipt,
  ], { stdin: Buffer.from(`
BEGIN;
SET LOCAL app.current_tenant TO :'tenant';
SELECT json_build_object('issuer', actor_issuer, 'subject', actor_subject, 'source', source,
    'accessions', accession_ids, 'timed', recorded_at <= clock_timestamp())
FROM accession_passport_reads WHERE id=:'receipt'::uuid;
ROLLBACK;
`) })
  assert.equal(result.exitCode, 0, 'Read passport receipt from restored PostgreSQL')
  assert.deepEqual(JSON.parse(result.stdout.toString()), {
    issuer, subject, source, accessions: [accession], timed: true,
  })
}

function passportReceipts(tenant, requestId, exportId = '') {
  const result = Bun.spawnSync([
    'psql', '-XqAt', DATABASE_URL, '-v', 'ON_ERROR_STOP=1', '-v', 'tenant=' + tenant,
    '-v', 'request=' + requestId, '-v', 'export=' + exportId,
  ], { stdin: Buffer.from(`
BEGIN;
SET LOCAL app.current_tenant TO :'tenant';
SELECT json_build_object(
    'import', (SELECT json_build_object('id', id, 'issuer', actor_issuer,
        'subject', actor_subject, 'mode', mode, 'records', record_count,
        'digest', encode(source_sha256, 'hex'), 'time', recorded_at)
        FROM accession_passport_imports WHERE request_id = :'request'::uuid),
    'export', (SELECT json_build_object('issuer', actor_issuer, 'subject', actor_subject,
        'accessions', accession_ids, 'digest', csv_sha256, 'time', recorded_at)
        FROM accession_passport_exports WHERE id = NULLIF(:'export','')::uuid));
ROLLBACK;
`) })
  assert.equal(result.exitCode, 0, 'Inspect passport receipts with the restricted runtime role')
  return JSON.parse(result.stdout.toString())
}

function changeAccessionGrant(subject, action, grant) {
  assert(['read', 'write'].includes(action))
  const permission = 'germplasm:accession:' + action
  const command = Bun.spawnSync([
    'psql', '-XqAt', '-h', PILOT_PG_SOCKET, '-p', PGPORT, '-U', 'bootstrap', '-d', database,
    '-v', 'ON_ERROR_STOP=1', '-v', 'issuer=' + issuer, '-v', 'subject=' + subject,
    '-v', 'tenant=' + state.tenant, '-v', 'permission=' + permission,
  ], {
    stdin: Buffer.from(`
WITH member AS (
    SELECT m.id FROM memberships m
    JOIN users u ON u.id = m.user_id
    JOIN organizations o ON o.id = m.organization_id
    WHERE u.external_issuer = :'issuer' AND u.external_subject = :'subject'
      AND o.tenant_id = :'tenant'::uuid AND m.status = 'active'
)
${grant
    ? `INSERT INTO membership_permissions (membership_id, permission)
       SELECT id, :'permission' FROM member`
    : `DELETE FROM membership_permissions USING member
       WHERE membership_id = member.id AND permission = :'permission'`}
RETURNING permission;
`),
  })
  assert.equal(command.exitCode, 0, 'Reconcile the member grant in the disposable restore')
  assert.equal(command.stdout.toString().trim(), permission)
}

function passportDeliveryCounts() {
  const query = Bun.spawnSync([
    'psql', '-XqAt', DATABASE_URL, '-v', 'ON_ERROR_STOP=1', '-v', 'tenant=' + state.tenant,
  ], { stdin: Buffer.from(`
BEGIN READ ONLY;
SET LOCAL app.current_tenant TO :'tenant';
SELECT (SELECT count(*) FROM accession_passport_reads),
       (SELECT count(*) FROM accession_passport_exports);
ROLLBACK;
`) })
  assert.equal(query.exitCode, 0, 'Count passport delivery receipts in the restored organization')
  return query.stdout.toString().trim()
}

async function checkPassportExchange(tokens, identities) {
  const accessions = '/api/v2/seed-bank/accessions'
  const number = '000042'
  const name = 'OIDC, pilot'
  const pui = `urn:uuid:${randomUUID()}`
  const csv = 'number,name,common_crop_name,germplasm_pui,genus,species,country_of_origin_code,external_reference_source,external_reference_id\n'
    + `${number},"${name}",Rice,${pui},Oryza,sativa,ind,fixture.origin,00042\n`
  const requestId = randomUUID()
  const accession = await request(accessions, { token: tokens.editor, body: { number, name } })
  const detail = brapi + 'germplasm/' + accession.id
  const list = brapi + 'germplasm?germplasmDbId=' + accession.id
  const nativePassport = `${accessions}/${accession.id}/passport`
  const reviewer = identities[state.reviewer]
  await request(detail, { token: tokens.reviewer, status: 404 })

  const importPassport = async (token, status, contents = csv) => {
    const response = await requestResponse(`${accessions}/passports/import?mode=enrich`, {
      token, status, method: 'POST', body: contents,
      headers: { 'Content-Type': 'text/csv', 'Idempotency-Key': requestId },
    })
    if (status === 201) return response.json()
  }
  await importPassport(tokens.reviewer, 403)
  await importPassport(tokens.outsider, 403)
  const sourceDigest = createHash('sha256').update(csv).digest('hex')
  const preview = async (token, status = 200) => {
    const response = await requestResponse(
      accessions + '/passports/preview?mode=enrich&include_records=true&include_visibility=true',
      { token, status, method: 'POST', body: csv, headers: { 'Content-Type': 'text/csv' } },
    )
    if (status !== 200) return
    assert.equal(response.headers.get('cache-control'), 'no-store')
    const { valid, records, visibility, review_sha256: digest } = await response.json()
    assert.equal(valid, 1)
    assert.deepEqual(records, [{
      record: 2, number, name, common_crop_name: 'Rice', germplasm_pui: pui,
      genus: 'Oryza', species: 'sativa', country_of_origin_code: 'IND',
      external_reference_source: 'fixture.origin', external_reference_id: '00042',
    }])
    assert.deepEqual(visibility, {
      profile: 'passport', optional_fields: ['genus', 'countryOfOriginCode'], source_sha256: sourceDigest,
    })
    assert.match(digest, /^[0-9a-f]{64}$/)
    return digest
  }
  const review = await preview(tokens.editor)
  const commitReviewed = async (token, status, body = csv) => {
    const response = await requestResponse(accessions + '/passports/import/reviewed?mode=enrich', {
      token, status, method: 'POST', body,
      headers: { 'Content-Type': 'text/csv', 'Idempotency-Key': requestId, 'X-Passport-Review': review },
    })
    return response.json()
  }
  await preview(tokens.reviewer, 403)
  await preview(tokens.outsider, 403)
  await commitReviewed(tokens.reviewer, 403)
  await commitReviewed(tokens.outsider, 403)

  // A second authorized writer can check the same file but cannot adopt another actor's review.
  changeAccessionGrant(reviewer.subject, 'write', true)
  try {
    assert.notEqual(await preview(tokens.reviewer), review)
    assert.match((await commitReviewed(tokens.reviewer, 409)).message, /Run Check CSV again/)
  } finally {
    changeAccessionGrant(reviewer.subject, 'write', false)
  }
  const editor = identities[state.recorder].subject
  changeAccessionGrant(editor, 'write', false)
  try {
    await preview(tokens.editor, 403)
    await commitReviewed(tokens.editor, 403)
  } finally {
    changeAccessionGrant(editor, 'write', true)
  }
  assert.match((await commitReviewed(tokens.editor, 409, csv.replace(',ind,', ',IND,'))).message, /Run Check CSV again/)
  assert.equal(passportReceipts(state.tenant, requestId).import, null)
  await request(detail, { token: tokens.reviewer, status: 404 })
  assert.equal(await preview(tokens.editor), review)
  const receipt = await commitReviewed(tokens.editor, 201)
  assert.equal(receipt.imported, 1)
  await importPassport(tokens.editor, 409, csv.replace('Rice', 'Barley'))

  const expectedBrApi = {
    germplasmDbId: accession.id, accessionNumber: number, germplasmName: name, defaultDisplayName: name,
    germplasmPUI: pui, commonCropName: 'Rice', genus: 'Oryza', countryOfOriginCode: 'IND',
  }
  async function verifyProjection() {
    const projected = await readWithReceipt(detail, tokens.reviewer, 'x-passport-read-id')
    assert.deepEqual(projected.payload.result, expectedBrApi)
    verifyPassportRead(projected.receipt, reviewer.subject, accession.id, 'brapi_detail')
    const collection = await readWithReceipt(list, tokens.reviewer, 'x-passport-read-id')
    assert.deepEqual(collection.payload.result.data, [expectedBrApi])
    verifyPassportRead(collection.receipt, reviewer.subject, accession.id, 'brapi_list')
    const complete = await readWithReceipt(nativePassport, tokens.reviewer, 'x-passport-read-id')
    const { creation, ...passport } = complete.payload
    assert.deepEqual(passport, {
      accession_id: accession.id, number, name, germplasm_pui: pui, common_crop_name: 'Rice',
      genus: 'Oryza', species: 'sativa', country_of_origin_code: 'IND',
      external_reference_source: 'fixture.origin', external_reference_id: '00042',
    })
    assert.equal(creation.batch_id, receipt.batch_id)
    assert.equal(creation.source_sha256, sourceDigest)
    assert.equal(creation.actor_issuer, issuer)
    assert.equal(creation.actor_subject, editor)
    verifyPassportRead(complete.receipt, reviewer.subject, accession.id, 'seed_bank_detail')
  }
  await verifyProjection()

  const exportPath = `${accessions}/passports/export?search=${number}`
  await requestResponse(exportPath, { token: tokens.outsider, status: 422 })
  const downloaded = await requestResponse(exportPath, { token: tokens.reviewer })
  const exportId = downloaded.headers.get('x-passport-export-id')
  assert.match(exportId, /^[0-9a-f-]{36}$/)
  const exportBytes = await downloaded.text()
  const expectedExport = '"number:aum-text-v1","name","common_crop_name","germplasm_pui","genus","species","country_of_origin_code","external_reference_source","external_reference_id"\r\n'
    + `"text:${number}","text:${name}","text:Rice","text:${pui}","text:Oryza","text:sativa","text:IND","text:fixture.origin","text:00042"\r\n`
  assert.equal(exportBytes, expectedExport)
  const exportDigest = createHash('sha256').update(expectedExport).digest('hex')
  assert.equal(downloaded.headers.get('x-passport-export-sha256'), exportDigest)
  const inspected = passportReceipts(state.tenant, requestId, exportId)
  assert.deepEqual(inspected.import, {
    id: receipt.batch_id, issuer, subject: identities[state.recorder].subject,
    mode: 'enrich', records: 1, digest: createHash('sha256').update(csv).digest('hex'),
    time: inspected.import.time,
  })
  assert.deepEqual(inspected.export, {
    issuer, subject: identities[state.reviewer].subject, accessions: [accession.id], digest: exportDigest,
    time: inspected.export.time,
  })
  assert(Date.parse(inspected.import.time) <= Date.parse(inspected.export.time))
  assert.deepEqual(passportReceipts(identities[linked.outsider].tenant, requestId, exportId), { import: null, export: null })
  await request(detail, { token: tokens.outsider, status: 404 })

  changeAccessionGrant(reviewer.subject, 'read', false)
  try {
    const before = passportDeliveryCounts()
    for (const path of [detail, list, nativePassport, exportPath]) {
      const denied = await requestResponse(path, { token: tokens.reviewer, status: 403 })
      assert.equal(denied.headers.get('x-passport-read-id'), null)
      assert.equal(denied.headers.get('x-passport-export-id'), null)
    }
    assert.equal(passportDeliveryCounts(), before)
  } finally {
    changeAccessionGrant(reviewer.subject, 'read', true)
  }
  await verifyProjection()

  return async () => {
    // A retry after restart must still require the current grant, even for an existing receipt.
    changeAccessionGrant(editor, 'write', false)
    try {
      await commitReviewed(tokens.editor, 403)
    } finally {
      changeAccessionGrant(editor, 'write', true)
    }
    assert.deepEqual(await commitReviewed(tokens.editor, 201), receipt)
    assert.deepEqual(await importPassport(tokens.editor, 201), receipt)
    await verifyProjection()
    const recovered = await requestResponse(exportPath, { token: tokens.reviewer })
    assert.equal(await recovered.text(), expectedExport)
    assert.equal(recovered.headers.get('x-passport-export-sha256'), exportDigest)
    assert.deepEqual(passportReceipts(state.tenant, requestId, exportId), inspected)
  }
}

try {
  const identities = bindFixtureIdentities()
  await startApi()
  const editor = accessToken(state.recorder, identities[state.recorder])
  const reviewer = accessToken(state.reviewer, identities[state.reviewer])
  const outsider = accessToken(linked.outsider, identities[linked.outsider])
  const visitor = accessToken('unassigned@example.test', { ...identities[state.recorder], subject: randomUUID() })
  const incorrectAudience = accessToken(state.recorder, identities[state.recorder], 'different-client')
  await request(observation, { status: 401 })
  await request(observation, { token: incorrectAudience, status: 401 })
  await request(observation, { token: visitor, status: 403 })
  await request(observation, { token: outsider, status: 404 })
  await request(brapi + 'germplasm/' + linked.accession, { token: outsider, status: 404 })
  await request(brapi + 'plates/' + linked.plate, { token: outsider, status: 404 })
  await request('/api/auth/login', {
    status: 404, form: new URLSearchParams({ username: 'unused', password: 'unused' }),
  })
  await reconcile(reviewer, '75.5')
  const creationPath = nativeObservation + '/creation'
  const batchCreation = await request(creationPath, { token: reviewer })
  assert.deepEqual(batchCreation.batch, { id: state.batch, source: 'brapi' })
  assert.equal(batchCreation.actor.subject, identities[state.recorder].subject)
  assert.equal(batchCreation.actor.issuer, 'local')
  assert.equal(batchCreation.recorded_at_ms, state.batchCreatedAtMs)
  await request(creationPath, { token: outsider, status: 404 })
  const passport = await readWithReceipt(brapi + 'germplasm/' + linked.accession, reviewer, 'x-passport-read-id')
  assert.equal(passport.payload.result.germplasmDbId, linked.accession)
  verifyPassportRead(passport.receipt, identities[state.reviewer].subject)
  const recoverPassportExchange = await checkPassportExchange({ editor, reviewer, outsider }, identities)
  const served = await readWithReceipt(plotMeasurements, reviewer)
  const revisions = served.payload.map(row => ({ measurement_id: row.id, revision: row.revision }))
  assert.equal(revisions.find(row => row.measurement_id === measurement.observationDbId)?.revision, 1)
  verifyReadReceipt(served.receipt, identities[state.reviewer].subject, revisions, 'native_plot')
  assert.deepEqual(await readWithReceipt(plotMeasurements, outsider), { receipt: null, payload: [] })
  const brapiRead = await readWithReceipt(observation, reviewer)
  assert.equal(brapiRead.payload.result.observationDbId, measurement.observationDbId)
  assert.equal(brapiRead.payload.result.value, '75.5')
  const brapiRevisions = [{ measurement_id: measurement.observationDbId, revision: 1,
    study_id: state.study, plot_id: state.plots[0] }]
  verifyReadReceipt(brapiRead.receipt, identities[state.reviewer].subject, brapiRevisions, 'brapi_detail')
  const current = await request(nativeObservation, { token: editor })
  assert.equal(current.revision, 1)
  const reason = 'Confirmed the corrected ruler reading during the OIDC rehearsal'
  const body = {
    expected_revision: 1, request_id: randomUUID(), observation_unit_id: current.observation_unit_id,
    field_trait_id: current.field_trait_id, value: '76.0', reason,
  }
  const saved = await request(corrections, { token: editor, body })
  assert.equal(saved.id, measurement.observationDbId)
  assert.equal(saved.revision, 2)
  assert.equal(saved.value, '76.0')
  assert.deepEqual(await request(corrections, { token: editor, body }), saved)
  await stopApi()
  await startApi()

  await reconcile(reviewer, '76.0')
  await recoverPassportExchange()
  assert.deepEqual(await request(creationPath, { token: reviewer }), batchCreation)
  verifyPassportRead(passport.receipt, identities[state.reviewer].subject)
  verifyReadReceipt(served.receipt, identities[state.reviewer].subject, revisions, 'native_plot')
  verifyReadReceipt(brapiRead.receipt, identities[state.reviewer].subject, brapiRevisions, 'brapi_detail')
  const [original, latest, ...unexpected] = await request(corrections, { token: reviewer })
  assert.equal(unexpected.length, 0)
  assert.equal(original.actor.email, state.reviewer)
  assert.equal(original.before.value, '75')
  assert.equal(original.after.value, '75.5')
  assert.deepEqual(latest.actor, { issuer, subject: identities[state.recorder].subject, email: state.recorder })
  assert.equal(latest.reason, reason)
  assert.equal(latest.before.value, '75.5')
  assert.equal(latest.after.value, '76.0')
  assert.equal(latest.after.revision, 2)
  assert(latest.changed_at_ms >= original.changed_at_ms)
  assert(discoveryReads >= 2 && keyReads >= 2, 'Both production processes used issuer discovery and signing keys')
  console.log('Verified production-mode OIDC, restored accession/fieldbook/plate IDs, and attributed passport import, export, and revision history after restart.')
  console.log('Verified actor-bound passport reviews, changed-file rejection and write revocation before commit and replay.')
  console.log('Verified selected BrAPI fields, complete native passport access, and immediate grant revocation without delivery receipts.')
} finally {
  await stopApi()
  await provider.stop(true)
}
