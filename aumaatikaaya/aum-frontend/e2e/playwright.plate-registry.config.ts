import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: 'plate-registry.pilot.ts',
  workers: 1,
  timeout: 240_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: process.env.PLATE_PILOT_BASE_URL ?? 'http://127.0.0.1:5766',
    actionTimeout: 15_000,
    launchOptions: { executablePath: process.env.PLATE_PILOT_CHROMIUM },
  },
})
