/**
 * Zitadel browser login regression.
 *
 * Full loop: SPA login -> Zitadel (username + password + consent) ->
 * callback with code -> JWT access token -> Rust gateway past-auth proof.
 *
 * Env (dev spike defaults work out of the box):
 *   E2E_ZITADEL_USERNAME / E2E_ZITADEL_PASSWORD (default amina/Password1!)
 *   E2E_ZITADEL_ORG_ID (default bijmantra-alpha org from bootstrap output)
 *   E2E_TRIAL_API path stays on the OIDC-wired trial gateway.
 */

import { expect, test, type Page } from '@playwright/test'

const ZITADEL_USERNAME = process.env.E2E_ZITADEL_USERNAME || 'amina'
const ZITADEL_PASSWORD = process.env.E2E_ZITADEL_PASSWORD || 'Password1!'
const ZITADEL_ORG_ID = process.env.E2E_ZITADEL_ORG_ID || ''
const TENANT_CLAIM = 'urn:zitadel:iam:org:id'

type JwtPayload = {
  sub?: string
  aud?: string | string[]
  iss?: string
  exp?: number
  [TENANT_CLAIM]?: unknown
}

function decodeJwtPayload(token: string): JwtPayload {
  const payload = token.split('.')[1]
  if (!payload) {
    throw new Error('Token is not a JWT')
  }
  const normalized = payload.replace(/-/g, '+').replace(/_/g, '/')
  const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=')
  return JSON.parse(Buffer.from(padded, 'base64').toString('utf8')) as JwtPayload
}

async function fillFirstVisible(page: Page, selectors: string[], value: string) {
  for (const selector of selectors) {
    const locator = page.locator(selector).first()
    if (await locator.waitFor({ state: 'visible', timeout: 5_000 }).then(() => true).catch(() => false)) {
      await locator.fill(value)
      return
    }
  }
  throw new Error(`none of the login fields matched: ${selectors.join(', ')}`)
}

async function clickFirstVisible(page: Page, selectors: string[], required = true) {
  for (const selector of selectors) {
    const locator = page.locator(selector).first()
    if (await locator.waitFor({ state: 'visible', timeout: 8_000 }).then(() => true).catch(() => false)) {
      await locator.click()
      return true
    }
  }
  if (required) {
    throw new Error(`no clickable matched at ${page.url()}: ${selectors.join(', ')}`)
  }
  return false
}

async function completeZitadelLogin(page: Page) {
  // Step 1: username (loginname page).
  await fillFirstVisible(
    page,
    ['input[name="loginName"]', 'input[name="username"]', 'input[type="email"]', 'input[type="text"]'],
    ZITADEL_USERNAME
  )
  await clickFirstVisible(page, ['button[type="submit"]', 'button:has-text("Next")', 'button:has-text("Continue")'])

  // Step 2: password.
  await fillFirstVisible(page, ['input[name="password"]', 'input[type="password"]'], ZITADEL_PASSWORD)
  await clickFirstVisible(page, ['button[type="submit"]', 'button:has-text("Next")', 'button:has-text("Continue")', 'button:has-text("Sign in")'])

  // Step 3 (first contact only): consent to scopes/claims. Optional.
  await clickFirstVisible(
    page,
    [
      'button:has-text("Allow access")',
      'button:has-text("Allow")',
      'button:has-text("Accept")',
      'button:has-text("Consent")',
      'button:has-text("Authorize")',
    ],
    false
  )

  // The IdP round-trip (password check, session, consent) can take a while
  // on first contact; the token follows the callback, not the clicks.
  await page.waitForURL(/\/auth\/callback/, { timeout: 90_000 })
}

test.describe('Zitadel auth', () => {
  test.setTimeout(180_000)
  test('logs in through Zitadel and reaches the Rust gateway past-auth', async ({ page }) => {
    const tokenResponsePromise = page.waitForResponse(
      (response) =>
        response.url().includes('/oauth/v2/token') && response.request().method() === 'POST',
      { timeout: 60_000 }
    )

    await page.goto('/login')
    await page
      .locator('button:has-text("Zitadel")')
      .first()
      .waitFor({ state: 'visible', timeout: 30_000 })
    await page.locator('button:has-text("Zitadel")').first().click()

    await completeZitadelLogin(page)

    const tokenResponse = await tokenResponsePromise
    expect(tokenResponse.status()).toBe(200)

    const tokenBody = (await tokenResponse.json()) as { access_token?: string }
    expect(tokenBody.access_token).toBeTruthy()

    const jwt = decodeJwtPayload(tokenBody.access_token!)
    expect(jwt.sub).toBeTruthy()
    expect(jwt.iss).toContain('localhost:18080')
    expect(typeof jwt[TENANT_CLAIM]).toBe('string')
    expect((jwt[TENANT_CLAIM] as string).trim()).not.toBe('')
    if (ZITADEL_ORG_ID) {
      expect(jwt[TENANT_CLAIM]).toBe(ZITADEL_ORG_ID)
    }

    // Header-only identity must stay 401 on the OIDC-wired trial gateway.
    const trialPath = '/api/v2/trials/trials?page=1&pageSize=1'
    const headerOnlyStatus = await page.evaluate(async (path) => {
      const response = await fetch(path, {
        headers: { 'x-tenant-id': 'tenant.99', 'x-actor-id': 'actor.e2e-spoof' },
      })
      return response.status
    }, trialPath)
    expect(headerOnlyStatus).toBe(401)

    // Bearer JWT must get PAST auth (kernel tenancy may still deny: 403, never 401).
    const apiStatus = await page.evaluate(async ({ accessToken, path }) => {
      const response = await fetch(path, {
        headers: { Authorization: `Bearer ${accessToken}` },
      })
      return response.status
    }, { accessToken: tokenBody.access_token!, path: trialPath })
    expect(apiStatus).not.toBe(401)
  })
})
