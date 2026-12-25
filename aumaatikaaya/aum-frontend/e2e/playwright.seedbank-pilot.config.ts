import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: 'seedbank-import.pilot.ts',
  workers: 1,
  timeout: 120_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: process.env.SEEDBANK_PILOT_BASE_URL ?? 'http://127.0.0.1:5756',
    launchOptions: { executablePath: process.env.SEEDBANK_PILOT_CHROMIUM },
  },
})
