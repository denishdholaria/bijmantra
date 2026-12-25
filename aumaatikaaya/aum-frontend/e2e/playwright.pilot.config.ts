/**
 * Playwright pilot config — automated controlled-pilot execution.
 *
 * Separate from the main e2e suite: fresh browser context per test (no
 * storageState), full traces + screenshots, deterministic serial run,
 * artifacts under .ai/pilot/playwright/.
 */
import { defineConfig } from '@playwright/test';

const BASE_URL = process.env.E2E_BASE_URL || 'http://localhost:5656';
const ART = '/home/dennis/src/bijmantra/bijmantraorg/.ai/pilot/playwright';

export default defineConfig({
  testDir: './tests',
  testMatch: '**/pilot-*.pilot.ts',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 300000,
  expect: { timeout: 20000 },
  reporter: [
    ['list'],
    ['json', { outputFile: `${ART}/report/results.json` }],
  ],
  use: {
    baseURL: BASE_URL,
    trace: 'on',
    screenshot: 'on',
    video: 'off',
    viewport: { width: 1280, height: 720 },
    actionTimeout: 20000,
    navigationTimeout: 45000,
    ignoreHTTPSErrors: true,
  },
  outputDir: `${ART}/results`,
});
