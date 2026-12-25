// Local integration only. Use a fresh Unix-socket cluster and synthetic data.
// Neither a running API nor a hosted model is used.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

const { chromium } = createRequire(new URL('../aum-frontend/e2e/package.json', import.meta.url))('@playwright/test')
const xlsx = createRequire(new URL('../aum-frontend/package.json', import.meta.url))('@e965/xlsx')
const root = fileURLToPath(new URL('../', import.meta.url))
const dist = resolve(process.argv[2] ?? root + 'aum-frontend/dist')
const backend = root + 'aum-backend/'
const bin = backend + 'target/debug/'
for (const file of [dist + '/index.html', bin + 'migrate', bin + 'aum-wiring']) {
  assert.ok(existsSync(file), 'Build first. Missing ' + file)
}
const scratch = mkdtempSync('/tmp/reevu-integration-')
const env = { PATH: process.env.PATH, HOME: scratch }
const url = role => 'postgresql://' + role + '@localhost/reevu_test?host=' + scratch
const control = (...args) => execFileSync('pg_ctl', ['-D', scratch + '/data', ...args], { env })
function sql(input, database = 'reevu_test') {
  return execFileSync('psql', ['-XqAtw', '-v', 'ON_ERROR_STOP=1', '-h', scratch, '-U', 'bootstrap', '-d', database],
    { input, env, encoding: 'utf8' }).trim()
}

const file = 'worksheet.xlsx'
const steps = [
  ['inspect_file', { file_id: file }],
  ['read_spreadsheet', { file_id: file, offset: 560, limit: 1 }],
  ['export_excel', {}],
  ['list_trials', {}],
  null,
  ['list_trials', {}],
  null,
]
const answer = 'Completed worksheet and trial checks.'
let calls = 0
let fixtureError
const model = createServer(async (req, res) => {
  if (req.url !== '/v1/responses' || req.method !== 'POST') return res.writeHead(404).end()
  try {
    assert.equal(req.headers.authorization, 'Bearer local-test')
    const body = []
    for await (const chunk of req) body.push(chunk)
    const { input, tools } = JSON.parse(Buffer.concat(body))
    const step = calls++
    const action = steps[step]
    assert.notEqual(action, undefined)
    if (step === 0) {
      assert.ok(JSON.stringify(input).includes(file))
      assert.ok(!JSON.stringify(input).includes('last-plot'))
    }
    const previous = input.at(-1)
    if (step === 2) assert.ok(previous.output.includes('last-plot'))
    if (step === 3) assert.ok(!previous.output.includes('data_base64'))
    if (step === 4 || step === 6) {
      assert.deepEqual(JSON.parse(previous.output).map(row => row.name), ['Our trial'])
    }
    if (step === 6) {
      // A grant disappears while the model is composing its final response.
      sql('DELETE FROM membership_permissions')
    }
    if (action) assert.ok(tools.some(t => t.name === 'bijmantra_' + action[0]))
    const item = action
      ? { type: 'function_call', id: 'fc_' + step, call_id: 'c' + step,
          name: 'bijmantra_' + action[0], arguments: JSON.stringify(action[1]) }
      : { type: 'message', id: 'msg_' + step, role: 'assistant', content: [{ type: 'output_text', text: answer }] }
    const id = 'resp_' + step
    const events = [
      { type: 'response.created', response: { id } },
      { type: 'response.output_item.done', item },
      { type: 'response.completed', response: { id, status: 'completed', output: [item] } },
    ]
    res.writeHead(200, { 'content-type': 'text/event-stream' })
    res.end(events.map(e => 'data: ' + JSON.stringify(e) + '\n\n').join(''))
  } catch (error) {
    fixtureError ??= error
    res.writeHead(400).end()
  }
})

async function login(origin) {
  const email = 'reader@example.test'
  const password = randomBytes(18).toString('hex')
  const registered = await fetch(origin + '/api/auth/register', {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ email, password, name: 'Reader' }),
  })
  assert.ok(registered.ok)
  sql("INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id) " +
      "VALUES (gen_random_uuid(),'Our trial','local','test',gen_random_uuid()); " +
      "INSERT INTO memberships (id,user_id,organization_id,role,status) " +
      "SELECT gen_random_uuid(),u.id,o.id,'viewer','active' FROM users u CROSS JOIN organizations o; " +
      "INSERT INTO membership_permissions SELECT id,'germplasm:accession:read' FROM memberships; " +
      "INSERT INTO trials (id,name,tenant_id) SELECT gen_random_uuid(),name,tenant_id FROM organizations; " +
      "INSERT INTO trials (id,name,tenant_id) VALUES (gen_random_uuid(),'Private trial',gen_random_uuid());")
  const session = await fetch(origin + '/api/auth/login', { method: 'POST', body: new URLSearchParams({ email, password }) })
  assert.ok(session.ok)
  const { access_token: token } = await session.json()
  const headers = { authorization: 'Bearer ' + token }
  const user = await (await fetch(origin + '/api/auth/me', { headers })).json()
  assert.ok(user.tenant_id)
  return { token, user }
}

async function checkBrowser(browser, origin, session) {
  const page = await browser.newPage({ serviceWorkers: 'block' })
  await page.addInitScript(({ token, user }) => {
    localStorage.setItem('auth_token', token)
    localStorage.setItem('bijmantra-auth', JSON.stringify({
      state: { token, user, isAuthenticated: true, authProvider: 'local' }, version: 0,
    }))
  }, session)
  await page.route('**/*', route => {
    const url = new URL(route.request().url())
    if (url.origin !== origin) return route.abort()
    if (/^\/(api|brapi|genx)\//.test(url.pathname)) return route.continue()
    const asset = resolve(dist, url.pathname === '/reevu' ? 'index.html' : '.' + url.pathname)
    if (asset.startsWith(dist + sep) && existsSync(asset) && statSync(asset).isFile()) return route.fulfill({ path: asset })
    return route.abort()
  })
  await page.goto(origin + '/reevu', { waitUntil: 'domcontentloaded' })
  const attach = page.getByLabel('Attach files to REEVU').first()
  const send = page.getByRole('button', { name: 'Send message to REEVU' }).first()
  const tools = page.getByRole('button', { name: /Tools \([1-9]/ }).first()
  const ready = page.getByText('Data ready', { exact: true }).first()
  await tools.waitFor()
  const columns = Array.from({ length: 47 }, (_, i) => 'Trait ' + (47 - i))
  const rows = Array.from({ length: 561 }, (_, r) => columns.map((_, c) => r * 47 + c))
  rows.at(-1)[0] = 'last-plot'
  const book = xlsx.utils.book_new()
  xlsx.utils.book_append_sheet(book, xlsx.utils.aoa_to_sheet([columns, ...rows]), 'Field')
  await attach.setInputFiles({ name: file, mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    buffer: xlsx.write(book, { type: 'buffer', bookType: 'xlsx' }) })
  await ready.waitFor()
  await page.getByRole('textbox', { name: 'Message REEVU' }).first().fill('Export the last row and list my trials.')
  async function download(index) {
    const link = page.getByText('Download reevu-export.xlsx').nth(index)
    await link.waitFor()
    const [download] = await Promise.all([page.waitForEvent('download'), link.click()])
    const result = xlsx.read(readFileSync(await download.path()), { type: 'buffer' })
    return xlsx.utils.sheet_to_json(result.Sheets[result.SheetNames[0]], { header: 1 })
  }
  await send.click()
  await page.getByText(answer, { exact: true }).first().waitFor()
  assert.deepEqual(await download(0), [columns, rows.at(-1)])
  assert.equal(calls, 5)
  await attach.setInputFiles({ name: 'trial.csv', mimeType: 'text/csv', buffer: Buffer.from('plot,yield\nA,13') })
  await ready.waitFor()
  await tools.click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Tool', { exact: true }).selectOption('read_spreadsheet')
  await dialog.getByLabel('Attachment').selectOption({ label: 'trial.csv' })
  await dialog.getByRole('button', { name: 'Add step 1' }).click()
  await page.getByRole('button', { name: /Add step \(/ }).first().click()
  await dialog.getByLabel('Tool', { exact: true }).selectOption('export_excel')
  await dialog.getByRole('button', { name: 'Add step 2' }).click()
  await send.click()
  const [, [plot, value]] = await download(1)
  assert.equal(plot, 'A')
  assert.equal(Number(value), 13)
  assert.equal(calls, 5)
  const saved = await page.evaluate(() => JSON.stringify(localStorage))
  for (const value of [file, 'last-plot', 'reevu-export.xlsx', answer]) assert.ok(!saved.includes(value))
  assert.equal(sql("SELECT count(*) FROM reevu_tool_receipts WHERE outcome='ok' AND length(result_sha256)=64"), '6')
}

let postgres, service, browser
try {
  execFileSync('initdb', ['-D', scratch + '/data', '-U', 'bootstrap', '--auth-local=trust', '--auth-host=reject',
    '--no-locale', '--encoding=UTF8'], { env })
  control('-l', scratch + '/postgres.log', '-o', "-F -h '' -k " + scratch, '-w', 'start')
  postgres = true
  sql('CREATE ROLE aum_runtime LOGIN NOBYPASSRLS; CREATE ROLE aum_migrator LOGIN BYPASSRLS; ' +
      'CREATE DATABASE reevu_test OWNER aum_migrator;', 'postgres')
  execFileSync(bin + 'migrate', { env: { ...env, MIGRATOR_DATABASE_URL: url('aum_migrator') } })
  for (const script of ['provision_roles.sql', 'provision_reevu_research.sql']) sql(readFileSync(backend + 'scripts/' + script))
  model.listen(0, '127.0.0.1')
  await once(model, 'listening')
  service = spawn(bin + 'aum-wiring', [], { cwd: scratch, stdio: ['ignore', 'pipe', 'inherit'], env: {
    ...env, AUM_BIND_ADDR: '127.0.0.1:0', AUM_ENV: 'development', AUM_AUTH_MODE: 'local',
    JWT_SECRET: randomBytes(32).toString('hex'), AUM_RUN_MIGRATIONS: 'false',
    DATABASE_URL: url('aum_runtime'), WORKER_DATABASE_URL: url('aum_worker'),
    REEVU_RESEARCH_DATABASE_URL: url('aum_reevu_reader'), REEVU_CODEX_ENABLED: '1',
    REEVU_CODEX_BASE_URL: 'http://127.0.0.1:' + model.address().port + '/v1',
    REEVU_CODEX_API_KEY: 'local-test', REEVU_CODEX_MODEL: 'gpt-5.4',
    REEVU_CODEX_PROGRAM: process.env.REEVU_CODEX_PROGRAM || 'codex',
  } })
  const lines = createInterface({ input: service.stdout })
  const timer = setTimeout(() => lines.close(), 30000)
  let origin
  for await (const line of lines) {
    origin = line.match(/aum-wiring listening on (http:\/\/127\.0\.0\.1:\d+)/)?.[1]
    if (origin) break
  }
  clearTimeout(timer)
  assert.ok(origin, 'Local REEVU server did not start')
  const session = await login(origin)
  browser = await chromium.launch()
  await checkBrowser(browser, origin, session)
  const revoked = await fetch(origin + '/api/v2/chat/', {
    method: 'POST', headers: { authorization: 'Bearer ' + session.token, 'content-type': 'application/json' },
    body: JSON.stringify({ message: 'List my trials', allow_tools: true }),
  })
  assert.equal(calls, 7)
  assert.equal(revoked.status, 403)
  const denied = await revoked.json()
  assert.equal(denied.error.code, 'membership_changed')
  assert.ok(!('tool_results' in denied) && !('answer' in denied))
  console.log('Passed REEVU agent workbook, direct CSV, scoped reads, receipts and revocation during inference.')
} catch (error) {
  throw fixtureError ?? error
} finally {
  service?.kill()
  model.closeAllConnections()
  model.close()
  if (postgres) control('-m', 'immediate', '-w', 'stop')
  rmSync(scratch, { recursive: true, force: true })
  await browser?.close()
}
