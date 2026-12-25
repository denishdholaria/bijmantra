import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { expect, test, type APIRequestContext, type Page } from '@playwright/test'

const plans = '/api/v2/germplasm/lineage/plans'
const locus = '/crosses/lineage'
const reason = 'Reconciled the parent identifiers with the crossing record'

interface Fixture {
  tenant: string
  plan: string
  child: string
  maternal: string
  paternal: string
  corrected: string
  writer: string
  reviewer: string
}

function postgres(sql: string) {
  const url = new URL(process.env.LINEAGE_PILOT_DATABASE_URL ?? '')
  if (url.hostname !== '127.0.0.1' || url.pathname !== '/aum_cross_lineage_pilot_assurance') {
    throw new Error('Use the isolated crossing and pedigree fixture database')
  }
  return execFileSync('psql', ['-XqAt', '-v', 'ON_ERROR_STOP=1'], {
    input: sql, encoding: 'utf8',
    env: { ...process.env, PGHOST: url.hostname, PGPORT: url.port,
      PGDATABASE: url.pathname.slice(1), PGUSER: decodeURIComponent(url.username), PGPASSWORD: decodeURIComponent(url.password) },
  }).trim()
}

async function signIn(page: Page, email: string, password: string) {
  await page.goto('/login')
  await page.locator('input[type=email]').fill(email)
  await page.locator('input[type=password]').fill(password)
  const response = page.waitForResponse(r => new URL(r.url()).pathname === '/api/auth/login')
  await page.locator('button[type=submit]').click()
  expect((await response).status()).toBe(200)
  await page.waitForURL(/\/(gateway|dashboard)(?:[/?#]|$)/)
}

async function credentials(request: APIRequestContext, email: string, password: string) {
  const response = await request.post('/api/auth/login', { form: { username: email, password } })
  expect(response.status()).toBe(200)
  return { Authorization: 'Bearer ' + (await response.json()).access_token }
}

async function verifyLineage(page: Page, request: APIRequestContext, password: string, fixture: Fixture) {
  const headers = await credentials(request, fixture.reviewer, password)
  const { tenant, plan, child, maternal, paternal, corrected, reviewer, writer } = fixture
  const detail = await request.get(`${plans}/${plan}`, { headers })
  expect(detail.status()).toBe(200)
  expect(await detail.json()).toMatchObject({
    parent1_id: maternal, parent2_id: paternal,
    execution: { offspring_id: child, current_parent1_id: maternal, current_parent2_id: corrected, revision: 1, actor: { email: writer } },
  })
  const pedigree = await request.get('/brapi/v2/pedigree', { headers, params: { germplasmDbId: child } })
  expect(pedigree.status()).toBe(200)
  expect((await pedigree.json()).result.data[0]).toMatchObject({
    germplasmDbId: child, parents: [
      { germplasmDbId: maternal, parentType: 'FEMALE' }, { germplasmDbId: corrected, parentType: 'MALE' },
    ],
  })
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT count(*),bool_and(e.actor->>'email'='${writer}' AND p.parent2_id='${paternal}')
    FROM cross_executions e JOIN pedigree p ON p.id=e.pedigree_id WHERE e.plan_id='${plan}';
    SELECT revision,actor->>'email',reason,changed_at IS NOT NULL FROM pedigree_parentage_revisions WHERE plan_id='${plan}';
    ROLLBACK;`)).toBe(`1|t\n1|${reviewer}|${reason}|t`)
  const history = page.getByRole('region', { name: 'Parentage history' })
  await expect(history).toContainText('Revision 1')
  await expect(history).toContainText(reviewer)
  await expect(history).toContainText(reason)
  await expect(page.getByRole('link', { name: 'LINEAGE-BROWSER-OFFSPRING', exact: true }))
    .toHaveAttribute('href', `/seed-bank/accessions/${child}`)
  return history
}

test('plans, records and corrects a cross through the browser', async ({ page, request, browser, baseURL }, info) => {
  const password = process.env.LINEAGE_PILOT_PASSWORD!
  const tenant = randomUUID()
  const organization = randomUUID()
  const writer = `lineage-writer-${tenant}@example.test`
  const reviewer = `lineage-reviewer-${tenant}@example.test`
  for (const email of [writer, reviewer]) {
    expect((await request.post('/api/auth/register', { data: { email, password, name: 'Cross lineage fixture' } })).status()).toBe(200)
  }
  postgres(`BEGIN;
    INSERT INTO organizations (id,name,external_issuer,external_org_id,tenant_id,status)
      VALUES ('${organization}','Cross lineage fixture','local','${organization}','${tenant}','active');
    INSERT INTO memberships (id,user_id,organization_id,role,status)
      SELECT gen_random_uuid(),id,'${organization}','member','active' FROM users WHERE email IN ('${writer}','${reviewer}');
    INSERT INTO membership_permissions (membership_id,permission)
      SELECT id,permission FROM memberships CROSS JOIN (VALUES ('germplasm:accession:read'),('germplasm:accession:write')) grants(permission)
      WHERE organization_id='${organization}'; COMMIT;`)
  const headers = await credentials(request, writer, password)
  async function create(path: string, data: object) {
    const response = await request.post(path, { headers, data })
    expect(response.status(), await response.text()).toBe(200)
    return (await response.json()).id as string
  }
  const program = await create('/api/v2/core/programs', { name: 'Lineage browser program' })
  const [maternal, paternal, corrected] = await Promise.all(['MATERNAL', 'PATERNAL', 'REPLACEMENT'].map(number =>
    create('/api/v2/seed-bank/accessions', { number: `LINEAGE-BROWSER-${number}` })))
  await signIn(page, writer, password)
  await page.goto('/crosses/new')
  await page.getByRole('link', { name: 'Plan Cross and Record Offspring' }).click()
  await page.getByText('New crossing project', { exact: true }).click()
  await page.getByLabel('Project name').fill('Browser crossing project')
  await page.getByLabel('Breeding program').selectOption(program)
  const projectResponse = page.waitForResponse(r => new URL(r.url()).pathname === '/api/v2/germplasm/crossing-projects' && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Crossing Project' }).click()
  const project = (await (await projectResponse).json()).id
  await expect(page.getByLabel('Crossing project', { exact: true })).toHaveValue(project)
  await page.getByLabel('Female parent', { exact: true }).selectOption(maternal)
  await page.getByLabel('Male parent', { exact: true }).selectOption(paternal)
  const planResponse = page.waitForResponse(r => new URL(r.url()).pathname === plans && r.request().method() === 'POST')
  await page.getByRole('button', { name: 'Save Cross Plan' }).click()
  const saved = await planResponse
  expect(saved.status()).toBe(200)
  const plan = (await saved.json()).id
  const detail = page.getByRole('region', { name: 'Cross plan detail' })
  await expect(detail).toContainText('Pending execution')
  await detail.screenshot({ path: info.outputPath('cross-plan.png'), animations: 'disabled' })
  await page.getByLabel('Executed cross name', { exact: true }).fill('Browser executed cross')
  await page.getByLabel('Offspring accession number', { exact: true }).fill('LINEAGE-BROWSER-OFFSPRING')
  const execution = page.waitForResponse(r => new URL(r.url()).pathname === `${plans}/${plan}/execute`)
  await page.getByRole('button', { name: 'Record Execution' }).click()
  const executed = await execution
  expect(executed.status()).toBe(200)
  const child = (await executed.json()).offspring_id
  await expect(detail).toContainText('Browser executed cross')

  const fixture = { tenant, plan, child, maternal, paternal, corrected, writer, reviewer }
  const context = await browser.newContext({ baseURL })
  try {
    const colleague = await context.newPage()
    await signIn(colleague, reviewer, password)
    await colleague.goto(`${locus}?plan=${plan}`)
    await colleague.getByText('Correct Parentage', { exact: true }).click()
    await colleague.getByLabel('Corrected male parent', { exact: true }).selectOption(corrected)
    await colleague.getByLabel('Correction reason', { exact: true }).fill(reason)
    await colleague.getByRole('button', { name: 'Save Parentage Correction' }).click()
    await expect(colleague.getByRole('region', { name: 'Parentage history' })).toContainText(reason)
    const history = await verifyLineage(colleague, request, password, fixture)
    await history.screenshot({ path: info.outputPath('pedigree-revision.png'), animations: 'disabled' })
  } finally {
    await context.close()
  }
  await writeFile(process.env.LINEAGE_PILOT_STATE!, JSON.stringify(fixture), { mode: 0o600 })
})

test('reopens the pedigrees and history after restart', async ({ page, request }) => {
  const fixture: Fixture = JSON.parse(await readFile(process.env.LINEAGE_PILOT_STATE!, 'utf8'))
  const password = process.env.LINEAGE_PILOT_PASSWORD!
  await signIn(page, fixture.reviewer, password)
  await page.goto('/pedigree')
  await expect(page.getByText('Use Mock Data')).toHaveCount(0)
  await page.getByLabel('Germplasm', { exact: true }).selectOption(fixture.child)
  await expect(page.getByText('LINEAGE-BROWSER-REPLACEMENT', { exact: true }).filter({ visible: true })).toBeVisible()
  await expect(page.getByText(fixture.paternal, { exact: true })).toHaveCount(0)
  await page.getByRole('link', { name: 'View Recorded Cross Pedigrees', exact: true }).click()
  await page.getByRole('link', { name: 'Browser executed cross', exact: true }).click()
  await expect(page).toHaveURL(new RegExp(`plan=${fixture.plan}$`))
  await verifyLineage(page, request, password, fixture)
})

const inbox = '/api/v2/notifications'
const collection = '/api/v2/seed-bank/field-collections'
const scope = '/api/v2/platform/capabilities/me'

test('uses membership, persists a field draft once and analyses measured values', async ({ request, page }, info) => {
  const tenant = randomUUID()
  const organization = randomUUID()
  const other = randomUUID()
  const writer = 'field-' + tenant + '@example.test'
  const peer = 'peer-' + tenant + '@example.test'
  const foreign = 'visitor-' + tenant + '@example.test'
  const password = process.env.LINEAGE_PILOT_PASSWORD!
  for (const email of [writer, peer, foreign]) {
    expect((await request.post('/api/auth/register', { data: { email, password, name: 'Field entry' } })).status()).toBe(200)
  }
  expect((await request.get(scope)).status()).toBe(401)
  const headers = await credentials(request, writer, password)
  expect((await request.get(inbox, { headers })).status()).toBe(403)
  postgres("BEGIN; INSERT INTO organizations (id,name,external_issuer,external_org_id,tenant_id,status) VALUES " +
    "('" + organization + "','Field','local','" + organization + "','" + tenant + "','active')," +
    "('" + other + "','Other','local','" + other + "','" + other + "','active');" +
    "INSERT INTO memberships (id,user_id,organization_id,role,status) SELECT gen_random_uuid(),id," +
    "CASE WHEN email='" + foreign + "' THEN '" + other + "'::uuid ELSE '" + organization + "'::uuid END,'member','active' " +
    "FROM users WHERE email IN ('" + [writer, peer, foreign].join("','") + "');" +
    "INSERT INTO membership_permissions SELECT id,'germplasm:accession:read' FROM memberships WHERE organization_id IN ('" + organization + "','" + other + "');" +
    "INSERT INTO membership_permissions SELECT m.id,'germplasm:accession:write' FROM memberships m JOIN users u ON u.id=m.user_id WHERE u.email='" + writer + "';COMMIT;")
  const colleague = await credentials(request, peer, password)
  const outsider = await credentials(request, foreign, password)
  const me = await (await request.get(scope, { headers })).json()
  expect(me.organization_id).toBe(organization)
  expect(me.granted_permissions.sort()).toEqual(['germplasm:accession:read', 'germplasm:accession:write'])
  const data = { title: 'Private receipt', message: 'Return to your field notes', type: 'info' }
  expect((await request.post(inbox, { headers, data: { ...data, user_id: randomUUID() } })).status()).toBe(422)
  const sent = await request.post(inbox, { headers, data })
  expect(sent.status()).toBe(200)
  const message = await sent.json()
  for (const h of [colleague, outsider]) {
    expect(await (await request.get(inbox + '?user_id=' + me.user_id, { headers: h })).json()).toEqual([])
    await request.patch(inbox, { headers: h, data: { ids: [message.id], dismiss: true } })
  }
  const access = page.waitForResponse(r => new URL(r.url()).pathname === scope)
  await signIn(page, writer, password)
  expect((await access).status()).toBe(200)
  await page.goto('/notification-center')
  await expect(page.getByText(data.title)).toBeVisible()
  await page.getByRole('button', { name: 'Mark read', exact: true }).click()
  await expect(page.getByText(/· Read$/)).toBeVisible()
  await page.reload()
  await expect(page.getByText(/· Read$/)).toBeVisible()
  await page.getByRole('button', { name: 'Dismiss' }).click()
  await expect(page.getByText('No notifications.')).toBeVisible()
  await page.goto('/seed-bank/offline')
  await page.getByRole('button', { name: 'New Collection' }).click()
  await page.getByLabel('Genus *').fill('Oryza')
  await page.getByLabel('Species *').fill('sativa')
  await page.getByLabel('Country of Origin *').fill('India')
  await page.getByLabel('Seed/Sample Count').fill('0')
  await page.getByLabel('Additional Notes').fill('Field notes from offline entry')
  await page.getByRole('button', { name: 'Save Locally' }).click()
  await page.reload()
  await page.getByRole('button', { name: 'Mark for Sync' }).click()
  const count = () => postgres("BEGIN;SET LOCAL app.current_tenant='" + tenant + "';SELECT count(*) FROM accession_field_collections;ROLLBACK;")
  expect(count()).toBe('0')
  let submitted: Record<string, unknown> = {}
  await page.route('**' + collection, async route => {
    submitted = route.request().postDataJSON()
    const committed = await route.fetch()
    expect(committed.status(), await committed.text()).toBe(200)
    await route.abort()
  }, { times: 1 })
  await page.getByRole('button', { name: 'Sync Now' }).click()
  await page.getByRole('button', { name: 'Mark for Sync' }).click()
  expect(count()).toBe('1')
  await page.getByRole('button', { name: 'Sync Now' }).click()
  await page.getByRole('link', { name: 'View saved collection' }).click()
  const detail = page.getByRole('region', { name: 'Field collection' })
  await expect(detail).toContainText('Field notes from offline entry')
  await expect(detail).toContainText(me.user_id)
  const path = new URL(page.url()).pathname
  const get = '/api/v2' + path + '/field-collection'
  expect((await (await request.get(get, { headers: colleague })).json()).details.seedCount).toBe(0)
  expect(await (await request.get(get, { headers: outsider })).json()).toBeNull()
  expect((await request.post(collection, { headers: colleague, data: submitted })).status()).toBe(403)
  expect((await request.post(collection, { headers, data: { ...submitted, notes: 'changed' } })).status()).toBe(409)
  expect(count()).toBe('1')
  await detail.screenshot({ path: info.outputPath('saved-field-collection.png') })
  await writeFile(process.env.LINEAGE_PILOT_STATE! + '.field', JSON.stringify({ writer, path }), { mode: 0o600 })
  await page.goto('/genetic-diversity')
  const input = page.getByLabel('Sample dosages')
  await expect(page.getByRole('region', { name: 'Genotype results' })).toHaveCount(0)
  await input.fill('sample\tpopulation\tM1\tM2\nA\tX\t0\t0\nB\tX\t0\t2\nC\tY\t2\t0\nD\tY\t2\t2')
  await page.getByRole('button', { name: 'Analyse genotypes' }).click()
  const results = page.getByRole('region', { name: 'Genotype results' })
  await expect(results).toContainText('Nei differentiation (Gst) · 0.50000')
  await expect(results.getByRole('img')).toBeVisible()
  await page.screenshot({ path: info.outputPath('population-results.png'), fullPage: true })
  await page.route('**/api/v2/compute/population', route => route.fulfill({
    status: 503, contentType: 'application/json', body: JSON.stringify({ message: 'Computation interrupted' }),
  }), { times: 1 })
  await page.getByRole('button', { name: 'Analyse genotypes' }).click()
  await expect(page.getByRole('alert').first()).toBeVisible()
  await expect(results).toHaveCount(0)
  await input.fill('sample\tM1\tM2\nA\t0\t2\nB\t.\t0\nC\t1\t0')
  await page.getByRole('button', { name: 'Analyse genotypes' }).click()
  await expect(page.getByText(/Each diploid dosage/)).toBeVisible()
  await expect(results).toHaveCount(0)
  await page.goto('/analysis/mixed-model')
  await page.getByLabel('Replicated observations').fill('genotype\tvalue\nA\t3\nA\t5\nB\t6\nB\t8\nC\t9\nC\t11')
  await page.getByRole('button', { name: 'Estimate variance' }).click()
  await expect(page.getByRole('region', { name: 'REML estimates' })).toContainText('Residual variance · 2.00000')
  const images: string[] = []
  page.on('request', r => images.push(new URL(r.url()).pathname))
  await page.goto('/images')
  await expect(page.getByText('Plot image browsing is unavailable on this server.')).toBeVisible()
  expect(images).toContain('/brapi/v2/serverinfo')
  expect(images).not.toContain('/brapi/v2/images')
})

test('reopens the collection and personal inbox after restart', async ({ page }) => {
  const saved = JSON.parse(await readFile(process.env.LINEAGE_PILOT_STATE! + '.field', 'utf8'))
  await signIn(page, saved.writer, process.env.LINEAGE_PILOT_PASSWORD!)
  await page.goto(saved.path)
  await expect(page.getByRole('region', { name: 'Field collection' })).toContainText('Field notes from offline entry')
  await page.goto('/notification-center')
  await expect(page.getByText('No notifications.')).toBeVisible()
})
