use aum_admin::{ResolvedMembership, User, UserStore};
use aum_contracts::ContractError;
use axum::extract::State;
use axum::http::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;

use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::AuthenticatedUser;

/// Returns session management routes.
pub fn session_routes(state: AuthState) -> Router {
    Router::new()
        .route("/sessions", get(list_sessions).post(create_session))
        .route("/sessions/switch", post(switch_session))
        .with_state(state)
}

async fn list_sessions(
    State(state): State<AuthState>,
    user: AuthenticatedUser,
) -> Json<Vec<SessionRecord>> {
    Json(state.sessions.list_sessions(&user.subject).await)
}

async fn create_session(
    State(state): State<AuthState>,
    user: AuthenticatedUser,
) -> Json<SessionRecord> {
    Json(state.sessions.create_session(&user.subject).await)
}

async fn switch_session(
    State(state): State<AuthState>,
    user: AuthenticatedUser,
    Json(request): Json<crate::SwitchSessionRequest>,
) -> Result<Json<SessionRecord>, StatusCode> {
    match state
        .sessions
        .switch_session(&user.subject, request.session_id)
        .await
    {
        Ok(session) => Ok(Json(session)),
        Err(_) => Err(StatusCode::NOT_FOUND),
    }
}

// --- Auth system (local password + JWT) ---

#[derive(Clone, Serialize)]
/// A session record.
pub struct SessionRecord {
    /// Session ID.
    pub id: Uuid,
    /// User ID.
    pub user_id: String,
    /// Creation timestamp.
    pub created_at: u64,
}

#[async_trait::async_trait]
/// Store trait for sessions.
pub trait SessionStore: Send + Sync {
    /// Create a session.
    async fn create_session(&self, user_id: &str) -> SessionRecord;
    /// List sessions for a user.
    async fn list_sessions(&self, user_id: &str) -> Vec<SessionRecord>;
    /// Switch to a different session.
    async fn switch_session(
        &self,
        user_id: &str,
        session_id: Uuid,
    ) -> Result<SessionRecord, ContractError>;
}

#[derive(Clone)]
/// In-memory session store.
pub struct InMemorySessionStore {
    sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<SessionRecord>>>>,
    active: Arc<std::sync::Mutex<std::collections::HashMap<String, Uuid>>>,
}

impl Default for InMemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemorySessionStore {
    /// Create a new in-memory session store.
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            active: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }
}

#[async_trait::async_trait]
impl SessionStore for InMemorySessionStore {
    async fn create_session(&self, user_id: &str) -> SessionRecord {
        let session = SessionRecord {
            id: Uuid::now_v7(),
            user_id: user_id.to_string(),
            created_at: now() as u64,
        };
        self.sessions
            .lock()
            .unwrap()
            .entry(user_id.to_string())
            .or_default()
            .push(session.clone());
        self.active
            .lock()
            .unwrap()
            .insert(user_id.to_string(), session.id);
        session
    }

    async fn list_sessions(&self, user_id: &str) -> Vec<SessionRecord> {
        self.sessions
            .lock()
            .unwrap()
            .get(user_id)
            .cloned()
            .unwrap_or_default()
    }

    async fn switch_session(
        &self,
        user_id: &str,
        session_id: Uuid,
    ) -> Result<SessionRecord, ContractError> {
        let sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get(user_id)
            .and_then(|items| items.iter().find(|item| item.id == session_id))
            .cloned()
            .ok_or(ContractError::NotFound)?;
        drop(sessions);
        self.active
            .lock()
            .unwrap()
            .insert(user_id.to_string(), session_id);
        Ok(session)
    }
}

/// PostgreSQL-backed session store.
pub struct PgSessionStore {
    pool: sqlx::PgPool,
}

impl PgSessionStore {
    /// Create a new PostgreSQL session store.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<(), ContractError> {
        let sql = r#"CREATE TABLE IF NOT EXISTS auth_sessions (id UUID PRIMARY KEY, user_id TEXT NOT NULL, created_at BIGINT NOT NULL, active BOOLEAN NOT NULL DEFAULT FALSE);"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl SessionStore for PgSessionStore {
    async fn create_session(&self, user_id: &str) -> SessionRecord {
        let session = SessionRecord {
            id: Uuid::now_v7(),
            user_id: user_id.to_string(),
            created_at: now() as u64,
        };
        let _ = sqlx::query(
            "INSERT INTO auth_sessions (id, user_id, created_at, active) VALUES ($1, $2, $3, TRUE)",
        )
        .bind(session.id)
        .bind(&session.user_id)
        .bind(session.created_at as i64)
        .execute(&self.pool)
        .await;
        let _ =
            sqlx::query("UPDATE auth_sessions SET active = FALSE WHERE user_id = $1 AND id <> $2")
                .bind(user_id)
                .bind(session.id)
                .execute(&self.pool)
                .await;
        session
    }

    async fn list_sessions(&self, user_id: &str) -> Vec<SessionRecord> {
        sqlx::query_as::<_, (Uuid, String, i64)>("SELECT id, user_id, created_at FROM auth_sessions WHERE user_id = $1 ORDER BY created_at")
            .bind(user_id)
            .fetch_all(&self.pool)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(id, user_id, created_at)| SessionRecord {
                id,
                user_id,
                created_at: created_at as u64,
            })
            .collect()
    }

    async fn switch_session(
        &self,
        user_id: &str,
        session_id: Uuid,
    ) -> Result<SessionRecord, ContractError> {
        let session = self
            .list_sessions(user_id)
            .await
            .into_iter()
            .find(|session| session.id == session_id)
            .ok_or(ContractError::NotFound)?;
        let _ = sqlx::query("UPDATE auth_sessions SET active = FALSE WHERE user_id = $1")
            .bind(user_id)
            .execute(&self.pool)
            .await;
        let result =
            sqlx::query("UPDATE auth_sessions SET active = TRUE WHERE user_id = $1 AND id = $2")
                .bind(user_id)
                .bind(session_id)
                .execute(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(session)
    }
}

#[derive(Clone)]
/// Session manager.
pub struct SessionManager {
    store: Arc<dyn SessionStore>,
}

impl SessionManager {
    /// Create a new session manager.
    pub fn new(store: Arc<dyn SessionStore>) -> Self {
        Self { store }
    }

    /// Create an in-memory session manager.
    pub fn in_memory() -> Self {
        Self::new(Arc::new(InMemorySessionStore::new()))
    }

    /// Create a new session.
    pub async fn create_session(&self, user_id: &str) -> SessionRecord {
        self.store.create_session(user_id).await
    }

    /// List sessions for a user.
    pub async fn list_sessions(&self, user_id: &str) -> Vec<SessionRecord> {
        self.store.list_sessions(user_id).await
    }

    /// Switch to a different session.
    pub async fn switch_session(
        &self,
        user_id: &str,
        session_id: Uuid,
    ) -> Result<SessionRecord, ContractError> {
        self.store.switch_session(user_id, session_id).await
    }
}

#[derive(Clone)]
/// Authentication state.
pub struct AuthState {
    /// User store handle.
    pub users: Arc<dyn UserStore>,
    /// JWT signing secret.
    pub jwt_secret: String,
    /// Optional OIDC verifier.
    pub oidc: Option<Arc<crate::OidcVerifier>>,
    /// Optional membership resolver.
    pub membership_resolver: Option<Arc<dyn aum_admin::MembershipResolver>>,
    /// Session manager handle.
    pub sessions: Arc<SessionManager>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ProfileOrganizationId {
    Legacy(i64),
    Organization(Uuid),
}

#[derive(Serialize)]
struct UserProfile {
    id: String,
    email: String,
    full_name: String,
    organization_id: ProfileOrganizationId,
    organization_name: Option<String>,
    tenant_id: Option<String>,
    is_demo: bool,
    is_active: bool,
    is_superuser: bool,
    roles: Vec<String>,
    permissions: Vec<String>,
}

impl From<User> for UserProfile {
    fn from(u: User) -> Self {
        UserProfile {
            id: u.id.to_string(),
            email: u.email,
            full_name: u.name,
            organization_id: ProfileOrganizationId::Legacy(1),
            organization_name: Some("BijMantra".into()),
            tenant_id: None,
            is_demo: false,
            is_active: u.is_active,
            is_superuser: u.is_superuser,
            roles: if u.is_superuser {
                vec!["admin".into()]
            } else {
                vec![]
            },
            permissions: vec![],
        }
    }
}

#[derive(Serialize)]
struct LoginResponse {
    access_token: String,
    token_type: String,
    user: UserProfile,
}

#[derive(Deserialize)]
struct LoginRequest {
    username: Option<String>,
    email: Option<String>,
    password: String,
}

#[derive(Deserialize)]
struct RegisterRequest {
    email: String,
    password: String,
    name: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Claims {
    sub: String,
    email: String,
    exp: usize,
    iat: usize,
}

fn now() -> usize {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize
}

fn issue_token(secret: &str, user: &User) -> std::result::Result<String, StatusCode> {
    let expiry_hours: usize = std::env::var("JWT_EXPIRY_HOURS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24);
    let claims = Claims {
        sub: user.id.to_string(),
        email: user.email.clone(),
        iat: now(),
        exp: now() + expiry_hours * 3600,
    };
    let key = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    encode(&Header::default(), &claims, &key).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn verify_token(secret: &str, token: &str) -> std::result::Result<Claims, StatusCode> {
    let key = DecodingKey::from_secret(secret.as_bytes()).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let data = decode::<Claims>(token, &key, &Validation::default())
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Ok(data.claims)
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer ").map(|t| t.to_string()))
        .or_else(|| {
            headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("bearer ").map(|t| t.to_string()))
        })
}

/// Authentication middleware.
pub async fn auth_middleware(
    State(s): State<AuthState>,
    headers: HeaderMap,
    request: Request<axum::body::Body>,
    next: Next,
) -> Result<axum::response::Response, StatusCode> {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    // Explicit public allowlist: only exact anonymous registration/login routes.
    // All other /api/auth/* routes require a valid bearer token.
    let public_auth = method == axum::http::Method::POST
        && (path == "/api/auth/register" || path == "/api/auth/login");
    if path == "/health"
        || (path == "/health/ready"
            && (method == axum::http::Method::GET || method == axum::http::Method::HEAD))
        || path == "/health/graph"
        || path == "/health/region"
        || path == "/brapi/v2/serverinfo"
        || public_auth
    {
        return Ok(next.run(request).await);
    }
    // Validate bearer token
    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut req = request;
    if let Some(verifier) = &s.oidc {
        let identity = verifier
            .verify(&token)
            .await
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let mut user = AuthenticatedUser {
            subject: identity.subject.clone(),
            email: identity.email.clone().unwrap_or_default(),
            issuer: identity.issuer.clone(),
            tenant_claim: identity.tenant_claim_value.clone(),
            tenant_id: None,
            permissions: vec![],
            is_admin: false,
        };
        if let Some(resolver) = &s.membership_resolver {
            match resolver
                .resolve(
                    &identity.issuer,
                    &identity.subject,
                    &identity.tenant_claim_value,
                )
                .await
            {
                Ok(m) => {
                    user.tenant_id = Some(m.tenant_id);
                    user.permissions = m.permissions.clone();
                    user.is_admin = m.is_admin;
                    req.extensions_mut().insert(m);
                }
                Err(_) => return Err(StatusCode::FORBIDDEN),
            }
        }
        req.extensions_mut().insert(user);
    } else {
        let claims = verify_token(&s.jwt_secret, &token)?;
        // Resolve administrator status from persisted user record (trusted source).
        let parsed_sub = uuid::Uuid::parse_str(&claims.sub).ok();
        let persisted_user = match parsed_sub {
            Some(uid) => s.users.get(uid).await.ok(),
            None => None,
        };
        if let Some(u) = &persisted_user {
            if !u.is_active {
                return Err(StatusCode::UNAUTHORIZED);
            }
        } else {
            // Unknown subject: reject.
            return Err(StatusCode::UNAUTHORIZED);
        }
        let mut user = AuthenticatedUser {
            subject: claims.sub.clone(),
            email: claims.email.clone(),
            issuer: "local".to_string(),
            tenant_claim: String::new(),
            tenant_id: None,
            permissions: vec![],
            is_admin: persisted_user
                .as_ref()
                .map(|u| u.is_superuser)
                .unwrap_or(false),
        };
        if let Some(resolver) = &s.membership_resolver {
            // Fail closed: a resolver error or missing membership leaves permissions empty
            // and tenant context unset; never manufacture scientific permissions here.
            let _ = resolver.resolve("local", &claims.sub, "").await.map(|m| {
                user.tenant_id = Some(m.tenant_id);
                user.permissions = m.permissions.clone();
                user.is_admin = m.is_admin
                    || persisted_user
                        .as_ref()
                        .map(|u| u.is_superuser)
                        .unwrap_or(false);
                req.extensions_mut().insert(m);
            });
        }
        req.extensions_mut().insert(user);
    }
    if let (Some(resolver), Some(membership)) = (
        s.membership_resolver,
        req.extensions().get::<ResolvedMembership>(),
    ) {
        let recheck = crate::MembershipRecheck::new(resolver, membership);
        req.extensions_mut().insert(recheck);
    }
    Ok(next.run(req).await)
}

/// Returns authentication routes.
pub fn auth_routes(state: AuthState) -> Router {
    Router::new()
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/auth/me", get(me))
        .route("/api/auth/refresh", post(refresh))
        .route("/api/auth/logout", post(logout))
        .route("/api/bootstrap-admin", post(bootstrap_admin))
        .with_state(state)
}

async fn register(
    State(s): State<AuthState>,
    Json(req): Json<RegisterRequest>,
) -> std::result::Result<Json<UserProfile>, StatusCode> {
    if s.oidc.is_some() {
        return Err(StatusCode::NOT_FOUND);
    }
    let email = req.email.clone();
    let user = s
        .users
        .register(aum_admin::RegisterUser {
            email: email.clone(),
            password: req.password,
            name: req.name,
        })
        .await
        .map_err(|e| match e {
            ContractError::Invalid(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
    // NOTE: registration never grants administrator privileges.
    Ok(Json(UserProfile::from(user)))
}

async fn login(
    State(s): State<AuthState>,
    axum::extract::Form(req): axum::extract::Form<LoginRequest>,
) -> std::result::Result<Json<LoginResponse>, StatusCode> {
    if s.oidc.is_some() {
        return Err(StatusCode::NOT_FOUND);
    }
    let email = req.email.or(req.username).unwrap_or_default();
    // Auto-register on first login (dev-friendly). In production, gate this behind AUM_AUTO_REGISTER.
    let user = match s.users.get_by_email(&email).await {
        Ok(u) => u,
        Err(_) => {
            if std::env::var("AUM_AUTO_REGISTER").as_deref() != Ok("1") {
                return Err(StatusCode::UNAUTHORIZED);
            }
            s.users
                .register(aum_admin::RegisterUser {
                    email: email.clone(),
                    password: req.password.clone(),
                    name: email.clone(),
                })
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        }
    };
    if !user.is_active {
        return Err(StatusCode::UNAUTHORIZED);
    }
    // verify password
    use argon2::password_hash::phc::PasswordHash;
    use argon2::{Argon2, PasswordVerifier};
    let parsed =
        PasswordHash::new(&user.password_hash).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Argon2::default()
        .verify_password(req.password.as_bytes(), &parsed)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let token = issue_token(&s.jwt_secret, &user)?;
    let (permissions, tenant_id) = if let Some(resolver) = &s.membership_resolver {
        match resolver.resolve("local", &user.id.to_string(), "").await {
            Ok(m) => (m.permissions, Some(m.tenant_id.to_string())),
            Err(_) => (vec![], None),
        }
    } else {
        (vec![], None)
    };
    let mut dev_user = UserProfile::from(user);
    dev_user.permissions = permissions;
    dev_user.tenant_id = tenant_id;
    // Fail closed: never manufacture scientific permissions when persisted grants are absent.
    Ok(Json(LoginResponse {
        access_token: token,
        token_type: "bearer".into(),
        user: dev_user,
    }))
}

async fn me(
    State(s): State<AuthState>,
    headers: HeaderMap,
    membership: Option<Extension<ResolvedMembership>>,
) -> std::result::Result<Json<UserProfile>, StatusCode> {
    if s.oidc.is_some() {
        let Extension(membership) = membership.ok_or(StatusCode::FORBIDDEN)?;
        let user = s
            .users
            .get(membership.user_id)
            .await
            .map_err(|_| StatusCode::FORBIDDEN)?;
        if !user.is_active {
            return Err(StatusCode::FORBIDDEN);
        }
        let mut profile = UserProfile::from(user);
        profile.organization_id = ProfileOrganizationId::Organization(membership.organization_id);
        profile.organization_name = None;
        profile.tenant_id = Some(membership.tenant_id.to_string());
        profile.permissions = membership.permissions;
        profile.is_superuser = false;
        profile.roles = if membership.is_admin {
            vec!["admin".into()]
        } else {
            vec![]
        };
        return Ok(Json(profile));
    }

    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let claims = verify_token(&s.jwt_secret, &token)?;
    // fetch user by id
    let id: uuid::Uuid = claims.sub.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user = s
        .users
        .get(id)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let (permissions, tenant_id) = if let Some(resolver) = &s.membership_resolver {
        match resolver.resolve("local", &claims.sub, "").await {
            Ok(m) => (m.permissions, Some(m.tenant_id.to_string())),
            Err(_) => (vec![], None),
        }
    } else {
        (vec![], None)
    };
    let mut dev_user = UserProfile::from(user);
    dev_user.permissions = permissions;
    dev_user.tenant_id = tenant_id;
    // Fail closed: never manufacture scientific permissions when persisted grants are absent.
    Ok(Json(dev_user))
}

async fn refresh(
    State(s): State<AuthState>,
    headers: HeaderMap,
) -> std::result::Result<Json<serde_json::Value>, StatusCode> {
    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let claims = verify_token(&s.jwt_secret, &token)?;
    let id: uuid::Uuid = claims.sub.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user = s
        .users
        .get(id)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    if !user.is_active {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let new_token = issue_token(&s.jwt_secret, &user)?;
    Ok(Json(serde_json::json!({
        "access_token": new_token,
        "token_type": "bearer"
    })))
}

async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn bootstrap_admin(
    State(s): State<AuthState>,
    headers: HeaderMap,
) -> std::result::Result<Json<serde_json::Value>, StatusCode> {
    // Require local bearer token
    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let claims = verify_token(&s.jwt_secret, &token)?;
    let uid = uuid::Uuid::parse_str(&claims.sub).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user = s
        .users
        .get(uid)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    if !user.is_active {
        return Err(StatusCode::UNAUTHORIZED);
    }
    // Optional allowlist
    let admins = std::env::var("AUM_ADMIN_EMAILS").unwrap_or_default();
    if !admins.is_empty() && !admins.split(',').any(|a| a.trim() == user.email) {
        return Err(StatusCode::FORBIDDEN);
    }
    // Bootstrap token required
    let expected = std::env::var("AUM_ADMIN_BOOTSTRAP_TOKEN").unwrap_or_default();
    if expected.is_empty() {
        return Err(StatusCode::FORBIDDEN);
    }
    let provided = headers
        .get("x-admin-bootstrap-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if provided != expected {
        return Err(StatusCode::FORBIDDEN);
    }
    match s.users.bootstrap_first_admin(uid).await {
        Ok(true) => Ok(Json(serde_json::json!({"status":"ok"}))),
        Ok(false) => Err(StatusCode::CONFLICT),
        Err(_) => Err(StatusCode::FORBIDDEN),
    }
}
