import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: 'cross-lineage.pilot.ts',
  workers: 1,
  timeout: 120_000,
  expect: { timeout: 15_000 },
  use: { baseURL: process.env.LINEAGE_PILOT_BASE_URL, actionTimeout: 15_000 },
})
