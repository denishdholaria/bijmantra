import { defineConfig } from '@playwright/test';

const baseURL = process.env.E2E_BASE_URL || 'http://localhost:5656';
const artifactDir = process.env.RELEASE_EVIDENCE_ARTIFACT_DIR || '/tmp/opencode/bijmantra-deep-browser-workflow/browser';

export default defineConfig({
  testDir: './tests/workflows',
  testMatch: '**/deep-workflow.browser.ts',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 900000,
  expect: { timeout: 20000 },
  reporter: [
    ['list'],
    ['json', { outputFile: `${artifactDir}/playwright-results.json` }],
  ],
  use: {
    baseURL,
    trace: 'on',
    screenshot: 'on',
    video: 'off',
    viewport: { width: 1440, height: 900 },
    actionTimeout: 30000,
    navigationTimeout: 60000,
  },
  outputDir: `${artifactDir}/test-results`,
});
