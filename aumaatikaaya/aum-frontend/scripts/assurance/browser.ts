import assert from 'node:assert/strict'
import { chromium } from 'playwright'
import { manifestPath, readinessPath } from '../../src/app/assurance/paths.ts'

const origin = new URL(process.argv[2] ?? 'http://127.0.0.1:5783')
assert.equal(origin.protocol, 'http:')
assert.equal(origin.hostname, '127.0.0.1')
const disabled = process.argv.includes('--disabled')
const evidence = await fetch(new URL(manifestPath, origin), { redirect: 'manual' })
if (disabled) {
  // A static SPA host may respond with index.html for unknown paths.
  assert.ok(evidence.status === 404 || !evidence.headers.get('content-type')?.includes('application/json'))
} else {
  assert.equal(evidence.status, 200)
  assert.equal(evidence.headers.get('cache-control'), 'no-store')
  const crossOrigin = await fetch(new URL(manifestPath, origin), { headers: { Origin: 'https://outside.example.test' } })
  assert.equal(crossOrigin.status, 404)
  const write = await fetch(new URL(manifestPath, origin), { method: 'POST' })
  assert.equal(write.status, 404)
  const rawRegistry = await fetch(new URL('/@fs/' + new URL('../../../module-assurance/registry.json', import.meta.url).pathname.slice(1) + '?raw', origin))
  assert.equal(rawRegistry.status, 403)
}

const browser = await chromium.launch()
try {
  const page = await browser.newPage({ serviceWorkers: 'block' })
  page.setDefaultTimeout(60_000)
  page.on('pageerror', error => console.error(`Browser error: ${error.message}`))
  const navigate = (path: string) => page.goto(new URL(path, origin).href, { waitUntil: 'commit' })
  const studyId = '7dae2e89-b60d-4a86-a47e-5387bf004a12'
  await page.addInitScript(() => {
    const token = 'browser-assurance-fixture'
    localStorage.setItem('auth_token', token)
    localStorage.setItem('bijmantra-auth', JSON.stringify({
      state: { token, user: null, isAuthenticated: true, authProvider: 'local' },
      version: 0,
    }))
  })
  // Keep the browser test on the app shell and transport. It does not start or write to a backend.
  await page.route(url => url.origin !== origin.origin, route => route.abort())
  const apiHeaders = { 'access-control-allow-origin': origin.origin, 'access-control-allow-headers': '*' }
  await page.route(url => url.pathname.startsWith('/api/'), route => route.fulfill({ json: [], headers: apiHeaders }))
  await page.route(url => url.pathname.startsWith('/brapi/'), route => {
    const path = new URL(route.request().url()).pathname
    return route.fulfill({ headers: apiHeaders, json: {
      metadata: { pagination: { totalPages: 1 } },
      result: path === `/brapi/v2/studies/${studyId}` ? {
        studyDbId: studyId, studyName: 'Assurance test study',
        studyDescription: 'A fixture served through the study client.', trialDbId: 'test-trial', layoutRefs: [],
      } : { data: [] },
    } })
  })
  await navigate(`/studies/${studyId}?view=field&keep=1`)
  await page.getByRole('heading', { name: 'Assurance test study' }).waitFor({ timeout: 120_000 }).catch(async error => {
    console.error(`Study page at ${page.url()}: ${(await page.locator('body').innerText()).slice(0, 500)}`)
    throw error
  })
  const note = page.locator('details').filter({ has: page.getByText('Developer’s Note', { exact: true }) })
  if (disabled) {
    assert.equal(await note.count(), 0)
    await navigate(readinessPath)
    await page.waitForLoadState('networkidle')
    assert.equal(await page.getByRole('heading', { name: 'Module readiness' }).count(), 0)
    console.log('Production app rendered the existing study and excluded the note and readiness route.')
  } else {
    await note.locator('summary').getByText('Study detail', { exact: true }).waitFor()
    assert.match(await note.locator('summary').innerText(), /Unassessed/)
    await note.locator('summary').focus()
    await page.keyboard.press('Enter')
    await note.getByRole('heading', { name: 'Related capabilities' }).waitFor()
    assert.match(await note.innerText(), /h1_observation_records_and_measurement_workflow\.observation_capture_and_entry/)
    assert.match(await note.innerText(), /Source and documentation references/)
    await page.getByRole('tab', { name: 'Overview' }).click()
    await page.waitForURL(/view=overview&keep=1/)
    assert.equal(await note.evaluate(element => (element as HTMLDetailsElement).open), true)

    await note.getByRole('link', { name: 'Readiness dashboard' }).focus()
    await page.keyboard.press('Enter')
    await page.getByRole('heading', { name: 'Module readiness' }).waitFor()
    await page.getByText('Registered implemented modules').waitFor()
    assert.equal(await note.count(), 0)
    const gblupModule = page.locator('details[id="j1_scientific_compute_execution_and_result_authority.genomic_prediction_gblup_and_related_methods"]')
    await gblupModule.locator('summary').focus()
    await page.keyboard.press('Enter')
    await gblupModule.getByText('Last implementation commit').waitFor()
    const resultPage = page.locator('details').filter({ has: page.getByText('GBLUP prediction and reliability', { exact: true }) })
    await resultPage.locator('summary').focus()
    await page.keyboard.press('Enter')
    await resultPage.getByRole('link', { name: '/gblup-analysis' }).focus()
    await page.keyboard.press('Enter')
    await note.locator('summary').getByText('GBLUP prediction and reliability', { exact: true }).waitFor()
    await navigate('/studies/new')
    await note.locator('summary').getByText('This page has no assurance record.').waitFor()
    await navigate('/login')
    await page.waitForLoadState('networkidle')
    assert.equal(await note.count(), 0)
    console.log('Verified study deep link, query navigation, keyboard expansion, capability evidence, dashboard navigation and unmapped route fallback.')
  }
} finally {
  await browser.close()
}
