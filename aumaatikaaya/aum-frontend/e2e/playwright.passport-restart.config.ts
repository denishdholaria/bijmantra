import { defineConfig } from '@playwright/test'
import seedBank from './playwright.seedbank-pilot.config'

// Separate from the full and selected-field runs. The harness pins core-only
// disclosure and provides a second, compatibility-only API on the same DB.
export default defineConfig({
  ...seedBank,
  testMatch: 'passport-restart.pilot.ts',
})
