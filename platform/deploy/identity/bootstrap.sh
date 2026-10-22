#!/usr/bin/env bash
# BijMantra identity bootstrap: recreate the full Zitadel dev topology
# (orgs, project, roles, apps, users, grants) against a FRESH instance.
#
# Usage:
#   ./bootstrap.sh [--url http://127.0.0.1:18080] [--host localhost:18080]
#                  [--project bijmantra-identity] [--admin-password Password1!]
#
# Prerequisites: identity stack up (compose.zitadel.yaml), first-instance
# defaults untouched (admin zitadel-admin, login-client PAT in bootstrap vol).
# Writes IDs + secrets to `.bootstrap.env` (git-ignored — never commit).
set -euo pipefail

ZITADEL_URL="${ZITADEL_URL:-http://127.0.0.1:18080}"
ZITADEL_HOST="${ZITADEL_HOST:-localhost:18080}"
COMPOSE_PROJECT="${COMPOSE_PROJECT:-bijmantra-identity}"
ADMIN_LOGIN="${ADMIN_LOGIN:-zitadel-admin@zitadel.localhost}"
ADMIN_PASSWORD="${ADMIN_PASSWORD:-Password1!}"
OUT=".bootstrap.env"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --url) ZITADEL_URL="$2"; shift 2 ;;
    --host) ZITADEL_HOST="$2"; shift 2 ;;
    --project) COMPOSE_PROJECT="$2"; shift 2 ;;
    --admin-password) ADMIN_PASSWORD="$2"; shift 2 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

jget() { python3 -c "import json,sys; print(json.load(sys.stdin).get('$1',''))"; }

echo "==> waiting for Zitadel at $ZITADEL_URL (Host: $ZITADEL_HOST)"
for _ in $(seq 1 60); do
  code=$(curl -s -o /dev/null -w "%{http_code}" -H "Host: $ZITADEL_HOST" \
    "$ZITADEL_URL/.well-known/openid-configuration" || true)
  [[ "$code" == "200" ]] && break
  sleep 3
done
[[ "$code" == "200" ]] || { echo "Zitadel not ready" >&2; exit 1; }

echo "==> reading login-client PAT from bootstrap volume"
VOL="$({ podman volume ls --format '{{.Name}}' 2>/dev/null | grep -E "${COMPOSE_PROJECT}.*bootstrap" || true; } | head -1)"
[[ -n "$VOL" ]] || { echo "bootstrap volume not found for $COMPOSE_PROJECT" >&2; exit 1; }
PAT=$(podman --cgroup-manager=cgroupfs run --rm -v "$VOL:/b:ro" \
  docker.io/library/postgres:17.10-alpine cat /b/login-client.pat)

api() { # api <path> <json-body>  (authenticated as login-client PAT)
  curl -s -H "Host: $ZITADEL_HOST" -H "Content-Type: application/json" \
    -H "Authorization: Bearer $PAT" -X POST "$ZITADEL_URL$1" -d "$2"
}

apipatch() { # apipatch <path> <json-body>  (password checks use PATCH)
  curl -s -H "Host: $ZITADEL_HOST" -H "Content-Type: application/json" \
    -H "Authorization: Bearer $PAT" -X PATCH "$ZITADEL_URL$1" -d "$2"
}

echo "==> admin session"
SESS_RESP=$(api /v2/sessions \
  "{\"checks\":{\"user\":{\"loginName\":\"$ADMIN_LOGIN\"}}, \"lifetime\":\"86400s\"}")
SID=$(echo "$SESS_RESP" | jget sessionId)
[[ -n "$SID" ]] || { echo "session failed: $SESS_RESP" >&2; exit 1; }
ADMIN_TOKEN=$(apipatch "/v2/sessions/$SID" \
  "{\"checks\":{\"password\":{\"password\":\"$ADMIN_PASSWORD\"}}}" | jget sessionToken)
[[ -n "$ADMIN_TOKEN" ]] || { echo "password check failed" >&2; exit 1; }

admin() { # admin <path> <json-body>  (authenticated as admin session)
  curl -s -H "Host: $ZITADEL_HOST" -H "Content-Type: application/json" \
    -H "Authorization: Bearer $ADMIN_TOKEN" -X POST "$ZITADEL_URL$1" -d "$2"
}

echo "==> orgs"
ALPHA=$(admin /v2/organizations '{"name":"bijmantra-alpha"}' | jget organizationId)
BETA=$(admin /v2/organizations '{"name":"bijmantra-beta"}' | jget organizationId)
[[ -n "$ALPHA" && -n "$BETA" ]] || { echo "org create failed" >&2; exit 1; }
echo "    alpha=$ALPHA beta=$BETA"

echo "==> project + roles"
PROJECT=$(admin /zitadel.project.v2.ProjectService/CreateProject \
  "{\"name\":\"bijmantra-api\", \"organizationId\":\"$ALPHA\", \"projectRoleAssertion\":true, \"projectRoleCheck\":true, \"hasProjectCheck\":true}" \
  | jget projectId)
[[ -n "$PROJECT" ]] || { echo "project create failed" >&2; exit 1; }
for role in "org_admin:Organization Admin" "agronomist:Agronomist" "viewer:Viewer"; do
  key="${role%%:*}"; disp="${role##*:}"
  admin /zitadel.project.v2.ProjectService/AddProjectRole \
    "{\"projectId\":\"$PROJECT\", \"roleKey\":\"$key\", \"displayName\":\"$disp\"}" >/dev/null
done

echo "==> machine app (client_credentials)"
MAPP=$(admin /zitadel.app.v2beta.AppService/CreateApplication \
  "{\"projectId\":\"$PROJECT\", \"name\":\"bijmantra-machine\", \"apiRequest\":{\"clientId\":\"bijmantra-machine\", \"authMethodType\":\"OIDC_AUTH_METHOD_TYPE_BASIC\"}}")
MACHINE_CID=$(echo "$MAPP" | python3 -c "import json,sys; print(json.load(sys.stdin)['apiResponse']['clientId'])")
MACHINE_SEC=$(echo "$MAPP" | python3 -c "import json,sys; print(json.load(sys.stdin)['apiResponse']['clientSecret'])")

echo "==> web app (code + PKCE, JWT access tokens)"
WAPP=$(admin /zitadel.app.v2beta.AppService/CreateApplication \
  "{\"projectId\":\"$PROJECT\", \"name\":\"bijmantra-web\", \"oidcRequest\":{\"redirectUris\":[\"http://127.0.0.1:18082/callback\", \"http://127.0.0.1:5656/auth/callback\", \"http://localhost:5656/auth/callback\", \"http://127.0.0.1:5657/auth/callback\", \"http://localhost:5657/auth/callback\"], \"responseTypes\":[\"OIDC_RESPONSE_TYPE_CODE\"], \"grantTypes\":[\"OIDC_GRANT_TYPE_AUTHORIZATION_CODE\", \"OIDC_GRANT_TYPE_REFRESH_TOKEN\"], \"appType\":\"OIDC_APP_TYPE_WEB\", \"authMethodType\":\"OIDC_AUTH_METHOD_TYPE_NONE\", \"accessTokenType\":\"OIDC_TOKEN_TYPE_JWT\", \"accessTokenRoleAssertion\":true, \"idTokenRoleAssertion\":true}}")
WEBAPP_ID=$(echo "$WAPP" | jget appId)
WEB_CID=$(echo "$WAPP" | python3 -c "import json,sys; print(json.load(sys.stdin)['oidcResponse']['clientId'])")
# NOTE: JWT flags must be set inline at creation. UpdateApplication silently
# drops oidcConfigurationRequest ("No changes" even for new values) — do not
# split create/update.

echo "==> machine user + secret"
MUID=$(admin /zitadel.user.v2.UserService/CreateUser \
  "{\"organizationId\":\"$ALPHA\", \"username\":\"spike-matrix\", \"machine\":{\"name\":\"spike matrix\", \"description\":\"BijMantra service account\", \"accessTokenType\":\"ACCESS_TOKEN_TYPE_JWT\"}}" \
  | jget id)
MSEC=$(admin /zitadel.user.v2.UserService/AddSecret "{\"userId\":\"$MUID\"}" \
  | jget clientSecret)

echo "==> human test user + org_admin grant"
HUID=$(admin /zitadel.user.v2.UserService/CreateUser \
  "{\"organizationId\":\"$ALPHA\", \"username\":\"amina\", \"human\":{\"profile\":{\"givenName\":\"Amina\", \"familyName\":\"Demo\"}, \"email\":{\"email\":\"amina@alpha.localhost\", \"isVerified\":true}, \"password\":{\"password\":\"Password1!\", \"changeRequired\":false}}}" \
  | jget id)
admin /zitadel.authorization.v2.AuthorizationService/CreateAuthorization \
  "{\"userId\":\"$HUID\", \"projectId\":\"$PROJECT\", \"organizationId\":\"$ALPHA\", \"roleKeys\":[\"org_admin\"]}" >/dev/null

cat > "$OUT" <<EOF
# Generated by bootstrap.sh — git-ignored, never commit.
ZITADEL_URL=$ZITADEL_URL
ZITADEL_HOST=$ZITADEL_HOST
ZITADEL_ORG_ALPHA=$ALPHA
ZITADEL_ORG_BETA=$BETA
ZITADEL_PROJECT=$PROJECT
ZITADEL_MACHINE_CLIENT_ID=$MACHINE_CID
ZITADEL_MACHINE_CLIENT_SECRET=$MACHINE_SEC
ZITADEL_WEB_CLIENT_ID=$WEB_CID
ZITADEL_MATRIX_USER=spike-matrix
ZITADEL_MATRIX_SECRET=$MSEC
ZITADEL_HUMAN_USER_ID=$HUID
EOF
chmod 600 "$OUT"

cat <<EOF
Done. Summary:
  orgs:    alpha=$ALPHA beta=$BETA
  project: $PROJECT
  web client (PKCE): $WEB_CID
  test user: amina (org_admin on bijmantra-api)
Wrote $OUT. Gateway env:
  BIJMANTRA_OIDC_ISSUER=http://localhost:18080
  BIJMANTRA_OIDC_AUDIENCE=$PROJECT
  BIJMANTRA_OIDC_TENANT_CLAIM=urn:zitadel:iam:org:id
  BIJMANTRA_OIDC_JWKS_URI=http://localhost:18080/oauth/v2/keys
EOF
