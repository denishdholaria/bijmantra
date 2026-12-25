import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: 'reference-catalog.pilot.ts',
  workers: 1,
  timeout: 120_000,
  expect: { timeout: 15_000 },
  use: { baseURL: process.env.REFERENCE_PILOT_BASE_URL },
})
