// Run only against the public pilot. Never print identities, request bodies or record IDs.
import { createRequire } from 'node:module'
import { strict as assert } from 'node:assert'
import { checkCommercialViews, checkLotBookmarks, guardLotReads, openResearchLots } from '../aum-frontend/e2e/helpers/seed-lot-navigation.mjs'
const { chromium, expect } = createRequire(new URL('../aum-frontend/e2e/package.json', import.meta.url))('@playwright/test')
const origin = 'https://pilot.bijmantra.org'
const shared = new Set(['/api/v2/notifications', '/api/v2/platform/capabilities/me'])
const confirmed = new Set()
const screens = [
  ['/seed-bank/accessions', null],
  ['/programs', 'Programs'],
  ['/trials', 'Trials'],
  ['/studies', 'Studies'],
  ['/observations/collect', 'Collect Observation'],
  ['/seed-bank/lots', 'Research Seed Lots'],
  ['/samples', 'Samples'],
  ['/plates', 'Sample Plates'],
  ['/ontologies', 'Ontologies'],
  ['/genomemaps', 'Genome Maps'],
  ['/markerpositions', 'Marker Positions'],
  ['/variables/td-preview', 'Trait Dictionary quality preview'],
  ['/images', 'Images'],
  ['/notification-center', 'Notification Center'],
  ['/seed-bank/offline', 'Offline Data Entry'],
  ['/pedigree', 'Pedigree Viewer'],
  ['/analysis/pedigree-viewer', 'Pedigree Viewer'],
  ['/genetic-diversity', 'Genetic Diversity'],
  ['/analysis/structure', 'Population Structure'],
  ['/population-genetics', 'Population Genetics'],
  ['/wasm-popgen', 'Population Analysis'],
  ['/analysis/mixed-model', 'Mixed Model Analysis'],
]
// Exercise the deployed shell at the reported tablet width and both sides of the rail breakpoint.
async function checkAssistantPanels(page) {
  const original = page.viewportSize()
  const chat = page.locator('[aria-label="REEVU chat"]')
  const rail = page.getByRole('navigation', { name: 'Assistant panels' })
  const button = name => page.getByRole('button', { name, exact: true })
  try {
    for (const width of [1023, 390, 768, 1440, 320]) {
      const desktop = width >= 768
      await page.setViewportSize({ width, height: 922 })
      await expect(rail).toBeVisible({ visible: desktop })
      await expect(chat).toBeHidden()
      await button('Toggle REEVU').click()
      await expect(chat).toBeVisible()
      // The desktop shell transitions dimensions for 700 ms on viewport changes.
      // Wait for the rail to reach the viewport edge before checking chat alignment.
      await expect.poll(async () => {
        const box = await chat.boundingBox()
        const strip = desktop ? await page.getByLabel('Right panel toggles', { exact: true }).boundingBox() : null
        if (!box || (desktop && (!strip || Math.abs(strip.x + strip.width - width) >= 1))) return false
        const edge = strip?.x ?? width
        return box.x >= 0 && box.width >= (desktop ? 320 : width) && Math.abs(box.x + box.width - edge) < 1
      }, { timeout: 3500, message: 'REEVU must fit beside the rail or fill the mobile screen' }).toBe(true)
      if (!desktop) await page.keyboard.press('Escape')
      await button(desktop ? 'Toggle notifications' : 'Notifications').click()
      await expect(page.getByRole('heading', { name: 'Notifications', exact: true })).toBeVisible()
      await expect(chat).toBeHidden()
      const agents = page.getByRole('heading', { name: 'ASTRA', exact: true })
      if (desktop) {
        await expect(rail.getByRole('button')).toHaveCount(2)
        await expect(button('Toggle agents panel')).toHaveCount(0)
      } else {
        await page.keyboard.press('Escape')
        await button('Toggle agents panel').click()
        await expect(agents).toBeVisible()
      }
      await page.keyboard.press('Control+/')
      await expect(chat).toBeVisible()
      await expect(agents).toBeHidden()
      await expect(page.getByRole('heading', { name: 'Notifications', exact: true })).toBeHidden()
      await page.keyboard.press('Escape')
      await expect(chat).toBeHidden()
      console.log('Assistant panels passed at', width, 'px')
    }
  } finally {
    await page.setViewportSize(original)
  }
}

let browser
let stage = 'pilot login'
try {
  assert(process.env.PILOT_LOGIN && process.env.PILOT_PASSWORD)
  browser = await chromium.launch()
  const page = await browser.newPage({ serviceWorkers: 'block' })
  page.setDefaultTimeout(22000)
  await page.goto(origin + '/login', { waitUntil: 'domcontentloaded' })
  await page.getByRole('button', { name: 'Continue with Zitadel', exact: true }).click()
  const login = page.locator('input[name=loginName i],input[name=username i],input[type=email],input[autocomplete=username]').first()
  await expect(login).toBeEditable()
  await page.waitForLoadState('load')
  assert.equal(new URL(page.url()).origin, origin)
  await login.fill(process.env.PILOT_LOGIN)
  const password = page.locator('input[type=password]').first()
  if (!(await password.isVisible())) await login.press('Enter')
  await expect(password).toBeEditable()
  assert.equal(new URL(page.url()).origin, origin)
  await password.fill(process.env.PILOT_PASSWORD)
  await password.press('Enter')
  await page.waitForURL(url => url.origin === origin && url.pathname === '/gateway', { timeout: 45000 })
  console.log('Pilot sign-in passed')
  const assertReadOnly = await guardLotReads(page)
  for (const [path, title] of screens) {
    stage = path
    const requests = []
    function report(response) {
      const url = new URL(response.url())
      if (url.origin !== origin || !/^\/(api\/v2|brapi\/v2)\//.test(url.pathname)) return
      if (shared.has(url.pathname) && response.status() === 200) confirmed.add(url.pathname)
      const resource = url.pathname.split('/').slice(1,4).join('/')
      if (!/^[a-z0-9/-]+$/i.test(resource)) return
      requests.push(`${response.request().method()} ${resource} ${response.status()}`)
    }
    page.on('response', report)
    try {
      await page.goto(origin + path, { waitUntil: 'domcontentloaded' })
      const marker = title ? page.getByRole('heading', { name: title, exact: true }).first()
        : page.getByRole('link', { name: 'Import CSV', exact: true })
      await expect(marker).toBeVisible({ timeout: 15000 })
      await page.waitForLoadState('networkidle', { timeout: 8000 }).catch(() => {})
      assert.equal(new URL(page.url()).pathname, path)
      assert.equal(await page.getByText('Something went wrong loading this page.', { exact: true }).count(), 0)
      if (path === '/programs') await checkAssistantPanels(page)
      if (path === '/seed-bank/lots') {
        assert(requests.includes('GET brapi/v2/seedlots 200'))
        await expect(page.locator('#main-content table').or(page.getByText('No registered seed lots found.', { exact: true }))).toBeVisible()
      }
      const unexpected = requests.filter(r => / [45]\d\d$/.test(r))
      if (path === '/genomemaps' || path === '/markerpositions') {
        assert(requests.includes('GET brapi/v2/maps 200'))
      }
      if (path === '/markerpositions') {
        assert(requests.includes('GET brapi/v2/markerpositions 200'))
        await expect(page.getByText('Recorded positions', { exact: true })).toBeVisible()
      }
      if (path === '/images') {
        assert(requests.includes('GET brapi/v2/serverinfo 200'))
        if (!requests.includes('GET brapi/v2/images 200')) {
          await expect(page.getByText('Plot image browsing is unavailable on this server.')).toBeVisible()
          console.log('Server does not advertise image browsing')
        }
      }
      if (path === '/notification-center') await expect(page.getByRole('alert')).toHaveCount(0)
      if (path === '/pedigree') await expect(page.getByLabel('Germplasm', { exact: true })).toBeVisible()
      if (path === '/genetic-diversity') {
        await expect(page.getByLabel('Sample dosages')).toHaveValue('')
        await expect(page.getByRole('button', { name: 'Analyse genotypes' })).toBeDisabled()
      }
      console.log(path, 'rendered', ...new Set(requests))
      if (unexpected.length) process.exitCode = 1
    } catch (error) {
      console.error(path, 'screen check failed', error.name, ...new Set(requests))
      process.exitCode = 1
    } finally {
      page.off('response', report)
    }
  }
  // Keep the canonical checks separate from compatibility redirects. Never log lot values.
  const failures = []
  page.on('response', response => {
    const url = new URL(response.url())
    if (url.origin === origin && /^\/(api|brapi)\/v2\//.test(url.pathname) && response.status() >= 400) {
      failures.push(response.status())
    }
  })
  for (const width of [1366, 390]) {
    await page.setViewportSize({ width, height: 900 })
    stage = 'commercial views at ' + width
    await checkCommercialViews(page)
    stage = 'Seed Bank navigation at ' + width
    const records = await openResearchLots(page)
    console.log(stage, 'passed')
    stage = 'research bookmarks at ' + width
    await checkLotBookmarks(page, records.find(row => row.contentMixture?.length)?.contentMixture[0].germplasmDbId)
    console.log(stage, 'passed')
    stage = 'commercial isolation after research at ' + width
    await checkCommercialViews(page, { warm: true })
    assertReadOnly()
    assert.deepEqual(failures, [])
    console.log(stage, 'passed')
  }
  for (const resource of shared) {
    if (!confirmed.has(resource)) {
      console.error('Missing successful shared request', resource)
      process.exitCode = 1
    }
  }
} catch (error) {
  console.error(stage, 'failed', error.name)
  process.exitCode = 1
} finally {
  await browser?.close()
}
