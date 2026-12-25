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

## Plate registry and 96-well restart test

Run this against a migrated `aum_plates_pilot_*` disposable PostgreSQL database
with the restricted API role. Start an isolated frontend on port 5766 pointed
at the isolated API. Set `PLATE_PILOT_DATABASE_URL` to the fixture database URL
and `PLATE_PILOT_STATE` to a private file for the synthetic logins and record IDs.
Run the two phases from `aum-frontend/e2e`, restarting only the isolated API
between them. The first phase creates a plate and accession-linked sample,
assigns well B3, and corrects it as a colleague with `genotyping.write`. It
verifies validation, retry, stale revisions, and tenant boundaries. After the
restart the original recorder opens the corrected assignment and its history
with `genotyping.read`. Each phase saves PNGs to its output directory.

```sh
bun run test --config=playwright.plate-registry.config.ts --grep 'can register' --output=test-results/plate-registry-registration
# Restart the isolated API against the same disposable database.
bun run test --config=playwright.plate-registry.config.ts --grep 'after the API restart' --output=test-results/plate-registry-restart
```
