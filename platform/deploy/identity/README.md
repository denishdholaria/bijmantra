# Identity cell (development): self-hosted Zitadel

Zitadel is an **external dependency**, not BijMantra source. We pin its
container images (see SHAs in `compose.zitadel.yaml`) and own only the
deployment wiring plus our org/project/role topology.

## Start

```bash
cd platform/deploy/identity
cp .env.example .env   # then replace all three secrets
podman compose -p bijmantra-identity -f compose.zitadel.yaml \
  --podman-args=--cgroup-manager=cgroupfs up -d
```

One-shot `podman run` calls need the same flag:
`podman --cgroup-manager=cgroupfs run ...`.

## Endpoints (loopback only)

| What | Where |
|---|---|
| OIDC discovery | `http://localhost:18080/.well-known/openid-configuration` (send `Host: localhost:18080`) |
| JWKS | `http://localhost:18080/oauth/v2/keys` |
| Login UI | `http://localhost:18081/ui/v2/login` (root `/` is 404 by design) |

First-instance admin: `zitadel-admin@zitadel.localhost` / password from
`cmd/setup/steps.yaml` default (`Password1!`) unless overridden at first boot.

## Gateway contract (locked by spike 2026-10-15, 7/7 wall checks)

```bash
BIJMANTRA_OIDC_ISSUER=http://localhost:18080
BIJMANTRA_OIDC_AUDIENCE=<zitadel project id, e.g. bijmantra-api>
BIJMANTRA_OIDC_TENANT_CLAIM=urn:zitadel:iam:org:id
```

Rules: exactly one active org per token (request scope
`urn:zitadel:iam:org:id:<org>` at login); roles stay out of admission —
capability/permission come from route/cell policy, never the token.
`BIJMANTRA_DEV_TRUST_HEADERS` is never `1` outside local dev.

## Secrets handling (audit 2026-10-16)

* `.bootstrap.env` — generated client secrets and object IDs. Git-ignored and
  **removed from tracking** after an earlier commit captured it. Rotate any
  secret that lived in git history before the public repo is refreshed.
* `.env` — masterkey, session-cookie secret, DB password. Git-ignored.
* Real values never belong in this directory; only `.env.example` is tracked.

## Token lifetimes and revocation SLA

Upstream Zitadel defaults issue **12h** access tokens (measured
`exp - iat = 43200s`), which means a suspended user stays authenticated until
the token expires. `compose.zitadel.yaml` pins the default-instance OIDC
settings to **10m** (measured `600s`).

Measured behaviour (2026-10-16):

| Event | Result |
|---|---|
| `grant_type=refresh_token` | new access token, new refresh token (rotation) |
| Reuse of an already-rotated refresh token | `Errors.OIDCSession.RefreshTokenInvalid` |
| User suspended, then refresh | `Errors.OIDCSession.RefreshTokenInvalid` (immediate) |
| User reactivated, old refresh | still invalid — must sign in again |

So **refresh revocation is immediate**, while a *signed* access token stays
valid for at most its lifetime (10m here). That lifetime is the revocation SLA.
These are instance-creation-time settings: changing them requires a fresh
instance (`down --volumes && up`), not a restart.

## Zitadel API lessons (save future debugging)

- The token claim `urn:zitadel:iam:org:id` only appears when login **requests**
  `urn:zitadel:iam:org:id:<orgId>`. Without that scope the token carries roles
  but no tenant, and the Rust wall denies every request (fail-closed by design).
- `client_credentials` uses a **machine username** (`spike-matrix`), not the
  app's numeric clientId. Machine secret via `UserService/AddSecret`.
- Set `accessTokenType=JWT` + role assertions **inline at application creation**.
  `UpdateApplication` silently drops `oidcConfigurationRequest` (reports
  `No changes` even for new values), so split create/update silently loses it.
- Requests to Zitadel are routed by `Host` header. `127.0.0.1:18080` returns
  404; use `localhost:18080` for issuer and JWKS. Both loopback stacks are
  published because `localhost` can resolve to `::1` only.
- Login UI session cookie (`sessions`) is HMAC-signed with
  `ZITADEL_SESSION_COOKIE_SECRET` (HKDF-SHA256, info
  `zitadel-login-session-cookie-v1`); forgeable for headless spikes.

## Host requirements

- Healthy rootless podman session
  (`systemctl --user is-system-running` must print `running`).
- Without `aardvark-dns`, container-name resolution is dead: the static
  `ipv4_address` lines carry the spike (subnet `10.89.0.0/24`; fix them if the
  network is ever recreated with a new subnet).
