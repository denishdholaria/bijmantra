/**
 * Study Create Browser Workflow Test
 * Verifies the end-to-end spine: list → new → fill → submit → detail → list shows created
 */

import { test, expect } from '@playwright/test'
import * as fs from 'fs'

const DEV_TOKEN = `Bearer ${fs.readFileSync('/tmp/opencode/dev_token.txt', 'utf8').trim()}`

test.describe('Study Create Workflow', () => {
  test.beforeEach(async ({ page }) => {
    // Seed localStorage for local auth provider:
    // - platformTransport reads 'auth_token' in constructor
    // - auth store persists to 'bijmantra-auth' and hydrates from it
    // - For local auth, both keys should have the token
    await page.addInitScript((token) => {
      localStorage.setItem('auth_token', token)
      localStorage.setItem('bijmantra-auth', JSON.stringify({
        state: { token, user: null, isAuthenticated: true, authProvider: 'local', error: null, isLoading: false, isAuthInitialized: true, _hasHydrated: true },
        version: 0
      }))
    }, DEV_TOKEN)
    
    // Wait for auth to hydrate
    await page.waitForTimeout(200)
  })

  test('Studies list → New Study → fill form → submit → Detail → List shows created', async ({ page }) => {
    // 1. Navigate to Studies list
    await page.goto('http://127.0.0.1:5173/studies', { waitUntil: 'networkidle', timeout: 30000 })
    await expect(page.locator('h1:has-text("Studies")').first()).toBeVisible({ timeout: 15000 })
    
    // Wait for query to complete (table should be visible since seed data exists)
    await expect(page.locator('table')).toBeVisible({ timeout: 20000 })
    
    // 2. Click New Study
    await page.click('a[href="/studies/new"]')
    await page.waitForURL('**/studies/new', { timeout: 15000 })
    await expect(page.locator('text=Create New Study')).toBeVisible({ timeout: 15000 })
    
    // 3. Fill the form - wait for dropdown data to load
    await page.waitForSelector('label:has-text("Study Code")', { timeout: 15000 })
    await page.fill('#code', 'ST-BROWSER-01')
    await page.fill('#studyName', 'Browser Workflow Study')
    
    // Select Trial (wait for dropdown to populate)
    await page.click('text=Select trial')
    // Wait for dropdown menu to appear and click the trial option
    await page.locator('text=TR1 — Trial 1').last().waitFor({ state: 'visible', timeout: 15000 })
    await page.locator('text=TR1 — Trial 1').last().click()
    
    // Select Location
    await page.click('text=Select location')
    await page.locator('text=LOC1 — Location 1').last().waitFor({ state: 'visible', timeout: 15000 })
    await page.locator('text=LOC1 — Location 1').last().click()
    
    // Select Season
    await page.click('text=Select season')
    await page.locator('text=SEA1 — Season 1').last().waitFor({ state: 'visible', timeout: 15000 })
    await page.locator('text=SEA1 — Season 1').last().click()
    
    // Optional: Study Type
    await page.fill('#studyType', 'browser-test')
    
    // 4. Submit
    const createPromise = page.waitForResponse(res => res.url().includes('/api/v2/trials/studies') && res.request().method() === 'POST')
    await page.click('button:has-text("Create Study")')
    const createResponse = await createPromise
    expect(createResponse.status()).toBe(200)
    
    // 5. Verify navigation to Study Detail
    await page.waitForURL(/\/studies\/[a-f0-9-]{36}/, { timeout: 20000 })
    await expect(page.locator('h1')).toContainText('Browser Workflow Study', { timeout: 15000 })
    await expect(page.locator('text=browser-test')).toBeVisible({ timeout: 10000 })
    
    // 6. Go back to list and verify created study appears
    await page.goto('http://127.0.0.1:5173/studies', { waitUntil: 'networkidle', timeout: 15000 })
    
    // Should show the created study in the table
    await expect(page.locator('text=ST-BROWSER-01')).toBeVisible({ timeout: 15000 })
    await expect(page.locator('text=Browser Workflow Study')).toBeVisible({ timeout: 10000 })
    await expect(page.locator('text=browser-test')).toBeVisible({ timeout: 10000 })
  })
})