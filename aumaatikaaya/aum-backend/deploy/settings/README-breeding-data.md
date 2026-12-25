# Regulated breeding-data deployment (BijMantra / AUM)

Adapted from Claude Code's HIPAA example. Starting point for regulated germplasm/breeding data deployments. Adjust to your jurisdiction.

## Goals
- Keep breeding data on-prem / in-region.
- Sandbox untrusted tool execution.
- Protect credentials and PII (researcher identities, pedigree records).
- Retain audit trails for regulatory inspection.

## Checklist
- [ ] Set `DATABASE_URL` to managed Postgres in-region; enable TLS.
- [ ] Put `aum-gateway` behind your IdP (Keycloak) with JWT validation.
- [ ] Restrict `aum-admin` user creation to admins; audit via `aum-monitoring`.
- [ ] Enable breeding-guidance rules (see docs/reevu-rules).
- [ ] Configure data retention in `aum-data`.
- [ ] Use MDM templates (deploy/mdm) to push settings to operator workstations.
- [ ] Keep deploy/settings/settings-strict.json as baseline for shared hosts.
