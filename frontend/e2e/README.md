# Frontend E2E Tests

Playwright coverage for the React prototype lives here. Test names and old fixture workflows are behavior evidence only; they do not certify production readiness or future cell ownership.

From `frontend/`:

```bash
bun run e2e:install
bun run e2e
bun run e2e:ui
bun run e2e:headed
bun run e2e:smoke
```

Set `BIJMANTRA_FRONTEND_DEV_COMMAND="bun run dev"` when the test configuration needs to launch the Vite server. Authentication and integration tests require explicitly configured local prototype services. Generated `playwright-report/`, `test-results/`, and authentication state are ignored and must not be committed.
