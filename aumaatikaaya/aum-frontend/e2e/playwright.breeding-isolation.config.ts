import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: 'breeding-isolation.pilot.ts',
  workers: 1,
  timeout: 240_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: process.env.BREEDING_ISOLATION_BASE_URL ?? 'http://127.0.0.1:5766',
    launchOptions: { executablePath: process.env.BREEDING_ISOLATION_CHROMIUM },
  },
})
