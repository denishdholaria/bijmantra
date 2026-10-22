# Identity cell runbook (Zitadel, development)

One page: what to run, what breaks, how to recover. Detail lives in
[README.md](README.md).

## Start / stop

```bash
cd platform/deploy/identity
cp .env.example .env          # then replace the three secrets

podman compose -p bijmantra-identity -f compose.zitadel.yaml \
  --podman-args=--cgroup-manager=cgroupfs up -d
./bootstrap.sh                # orgs, project, roles, apps, users, grants
```

`bootstrap.sh` prints the gateway variables and writes `.bootstrap.env`
(git-ignored, holds client secrets).

```bash
# stop, keep data        podman compose ... stop
# stop, DISCARD all data podman compose ... down --volumes   (then bootstrap again)
```

## Wire a gateway

```bash
BIJMANTRA_OIDC_ISSUER=http://localhost:18080
BIJMANTRA_OIDC_AUDIENCE=<ZITADEL_PROJECT from .bootstrap.env>
BIJMANTRA_OIDC_TENANT_CLAIM=urn:zitadel:iam:org:id
BIJMANTRA_OIDC_JWKS_URI=http://localhost:18080/oauth/v2/keys
BIJMANTRA_DEV_TRUST_HEADERS=0        # never 1 outside local dev
```

`localhost`, not `127.0.0.1` — Zitadel routes by `Host` and returns 404 for IP
literals.

## Frontend

```bash
VITE_AUTH_PROVIDER=zitadel
VITE_ZITADEL_ISSUER=http://localhost:18080
VITE_ZITADEL_CLIENT_ID=<ZITADEL_WEB_CLIENT_ID>
VITE_ZITADEL_PROJECT_ID=<ZITADEL_PROJECT>
VITE_ZITADEL_ORG_ID=<ZITADEL_ORG_ALPHA>   # active org; drives the tenant claim
bun run dev
```

Regression: `cd ../../frontend/e2e && E2E_SKIP_GLOBAL_AUTH_SETUP=true \
E2E_BASE_URL=http://127.0.0.1:<port> E2E_ZITADEL_ORG_ID=<org> \
bunx playwright test --project=zitadel-auth`

## Incident playbook

| Symptom | Cause | Action |
|---|---|---|
| `cannot resolve JWKS` / all requests 401 in OIDC mode | JWKS fetch failed (proxy, DNS, v6 loopback) | Check `.env`, `curl -H 'Host: localhost:18080' $ISSUER/oauth/v2/keys` |
| Login redirects back to login page | `/auth/callback` not treated as public, or redirect_uri unregistered | Route must be in the web app's `redirectUris`; re-create app via `bootstrap.sh` |
| Token has roles but no `urn:zitadel:iam:org:id` | Login did not request the org scope | Set `VITE_ZITADEL_ORG_ID` / pass orgId to `loginWithIdentityProvider` |
| `Errors.User.Code.Invalid` (garbled base64) | Reusing a single-use auth code | Always take the newest callback code |
| Login page "error occurred in Server Components render" | Login UI lost API address after a recreate | Restart login container so it re-resolves the API |
| Suspended user still has API access | access token valid until expiry | Bounded by token lifetime (10m here) |

## Recovery

```bash
./backup-drill.sh     # proves backup restores AND authenticates
```

Backups are plain `pg_dump -Fc` of the identity database. Restore procedure:
stop Zitadel, `pg_restore` into a fresh database, point the DSN at it, start.
Keep the same `ZITADEL_MASTERKEY` — it decrypts values stored in the database.

## Rotation / upgrades

* **Secret rotation:** change `ZITADEL_MASTERKEY` or the cookie secret only with
  a fresh instance (`down --volumes`); values in the database are sealed with it.
* **Version upgrade:** bump the digest-pinned images in `compose.zitadel.yaml`,
  run `down --volumes && up && ./bootstrap.sh`, then the E2E regression. Zitadel
  migrates its own schema on start.
* **Token lifetimes** are instance-creation settings; change
  `ZITADEL_DEFAULTINSTANCE_OIDCSETTINGS_ACCESSTOKENLIFETIME` and rebuild.