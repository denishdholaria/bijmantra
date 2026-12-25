import { expect } from '@playwright/test'

/** @typedef {import('@playwright/test').Page} Page */
/** @typedef {import('@playwright/test').Locator} Locator */
/** @typedef {{ seedLotDbId: string, seedLotName: string, contentMixture?: { germplasmDbId: string }[] }} Lot */

const researchRequest = /^\/(?:brapi\/v2\/seedlots|api\/v2\/(?:germplasm\/seed-lots|seed-bank\/seed-lots|seed-inventory))(?:\/|$)/i
const commercial = [
  ['dashboard', 'Seed Operations'],
  ['warehouse', 'Warehouse'],
  ['alerts', 'Stock Alerts'],
]

const lots = '/seed-bank/lots'

/**
 * @param {Page} page
 * @param {() => Promise<unknown>} navigate
 * @returns {Promise<Lot[]>}
 */
async function expectList(page, navigate, suffix = '') {
  const [response] = await Promise.all([
    page.waitForResponse(item => item.request().method() === 'GET'
      && new URL(item.url()).pathname === '/brapi/v2/seedlots'),
    navigate(),
  ])
  expect(response.status()).toBe(200)
  await expect(page).toHaveURL(url => url.pathname + url.search + url.hash === lots + suffix)
  const main = page.locator('#main-content')
  await expect(main.getByRole('heading', { name: 'Research Seed Lots', exact: true })).toBeVisible()
  const records = (await response.json()).result.data
  expect(Array.isArray(records)).toBe(true)
  if (records.length) {
    await expect(main.locator('tbody a').first()).toHaveAttribute('href', lots + '/' + records[0].seedLotDbId + suffix)
  } else {
    const empty = suffix.includes('germplasmDbId=') ? 'No registered seed lots linked to this accession.' : 'No registered seed lots found.'
    await expect(main.getByText(empty, { exact: true })).toBeVisible()
  }
  return records
}

/** @param {Page} page */
export async function openResearchLots(page) {
  await page.goto(new URL('/seed-bank/dashboard', page.url()).href)
  const main = page.locator('#main-content')
  await expect(main.getByRole('heading', { name: 'Seed Bank', exact: true })).toBeVisible()
  const link = main.getByRole('link', { name: 'Research Seed Lots', exact: true })
  await expect(link).toHaveAttribute('href', lots)
  return expectList(page, () => link.click())
}

/**
 * @param {Page} page
 * @param {string} [accessionId]
 */
export async function checkLotBookmarks(page, accessionId) {
  const suffix = accessionId ? '?germplasmDbId=' + encodeURIComponent(accessionId) + '#stock' : '?from=bookmark#stock'
  /** @type {Lot[]} */
  let records = []
  for (const bookmark of ['/seedlots', '/seed-operations/lots', '/seedlots/registry']) {
    records = await expectList(page, () => page.goto(new URL(bookmark + suffix, page.url()).href), suffix)
  }
  if (accessionId) {
    expect(records.length).toBeGreaterThan(0)
    expect(records.every(row => row.contentMixture?.some(item => item.germplasmDbId === accessionId))).toBe(true)
  }
  if (records.length) {
    const main = page.locator('#main-content')
    await main.locator('tbody a').first().click()
    await expect(page).toHaveURL(url => url.pathname + url.search + url.hash === lots + '/' + records[0].seedLotDbId + suffix)
    await expect(main.getByRole('heading', { name: records[0].seedLotName, exact: true })).toBeVisible()
    await expect(main.getByText(records[0].seedLotDbId, { exact: true })).toBeVisible()
    await expect(main.getByText('Loading stock movements…', { exact: true })).toHaveCount(0)
    await expect(main.getByRole('alert')).toHaveCount(0)
  }
}

/**
 * Keep the signed-in smoke check read-only, even if a future route starts submitting data.
 * @param {Page} page
 */
export async function guardLotReads(page) {
  let blocked = 0
  await page.route(url => researchRequest.test(url.pathname), route => {
    if (['GET', 'HEAD', 'OPTIONS'].includes(route.request().method())) return route.continue()
    blocked++
    return route.abort()
  })
  return () => expect(blocked, 'Unexpected research write during navigation').toBe(0)
}

/**
 * Use in-app navigation for the warm check to preserve the signed-in user's research queries.
 * @param {Page} page
 * @param {{ warm?: boolean, onScreen?: (main: Locator, route: string) => Promise<void> }} [options]
 */
export async function checkCommercialViews(page, { warm = false, onScreen } = {}) {
  let forbidden = 0
  const before = warm ? await page.evaluate(() => performance.timeOrigin) : null
  /** @param {import('@playwright/test').Request} request */
  const observe = request => {
    if (researchRequest.test(new URL(request.url()).pathname)) forbidden++
  }
  page.on('request', observe)
  try {
    for (const [route, heading] of commercial) {
      const path = '/seed-operations/' + route
      if (!warm) {
        await page.goto(new URL(path, page.url()).href, { waitUntil: 'domcontentloaded' })
      } else if (route === 'dashboard') {
        await page.getByRole('button', { name: 'Open STRATA application launcher', exact: true }).click()
        await page.getByPlaceholder('Search apps, pages...', { exact: true }).fill('Operations Overview')
        await page.getByRole('button', { name: /^Operations Overview\b.*Seed Operations/ }).click()
      } else {
        await page.locator('#main-content').getByRole('link', { name: heading, exact: true }).click()
      }
      const main = page.locator('#main-content')
      await expect(main.getByRole('heading', { level: 1 })).toBeVisible()
      await expect(page).toHaveURL(url => url.pathname === path)
      await expect(main.getByRole('heading', { name: heading, exact: true })).toBeVisible()
      await expect(main.getByText('Commercial inventory unavailable', { exact: true })).toBeVisible()
      await expect(main).not.toContainText(/research seed|seed lot registry|register seed lot|\bnew lot\b|stock movements|total stock|total lots|low stock|low viability|no alerts|dispatch ready|\b\d+(?:\.\d+)?\s*(?:kg|seed|lots?|g|%)?\b/i)
      await expect(main.locator('a[href^="/seed-bank"],a[href^="/seedlots"],a[href="/inventory"],a[href^="/seed-operations/lots"]')).toHaveCount(0)
      await expect(main.locator('table, input, select')).toHaveCount(0)
      if (warm) expect(await page.evaluate(() => performance.timeOrigin)).toBe(before)
      if (route === 'dashboard') {
        for (const target of ['samples', 'testing', 'quality-gate', 'batches', 'dispatch', 'track']) {
          await expect(main.locator('a[href="/seed-operations/' + target + '"]').first()).toBeVisible()
        }
      }
      if (onScreen) await onScreen(main, route)
      expect(forbidden, 'Commercial view requested research data').toBe(0)
    }
  } finally {
    page.off('request', observe)
    expect(forbidden, 'Commercial view requested research data').toBe(0)
  }
}
