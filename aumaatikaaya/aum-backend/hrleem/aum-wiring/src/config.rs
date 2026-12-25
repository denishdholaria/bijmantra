use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
/// Application environment.
pub enum Environment {
    /// Development environment.
    Development,
    /// Test environment.
    Test,
    /// Production environment.
    Production,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
/// Authentication mode.
pub enum AuthMode {
    /// Local authentication.
    Local,
    /// OIDC authentication.
    Oidc,
}

impl AuthMode {
    /// Returns the string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthMode::Local => "local",
            AuthMode::Oidc => "oidc",
        }
    }
}

impl Environment {
    /// Returns the string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Environment::Development => "development",
            Environment::Test => "test",
            Environment::Production => "production",
        }
    }
}

#[derive(Debug, Clone)]
/// Application configuration.
pub struct AppConfig {
    /// Application environment.
    pub environment: Environment,
    /// Authentication mode.
    pub auth_mode: AuthMode,
    /// JWT signing secret.
    pub jwt_secret: String,
    /// Optional database connection URL.
    pub database_url: Option<String>,
    /// Provider timeout in seconds.
    pub provider_timeout_secs: u64,
    /// Deployment region.
    pub region: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
/// Configuration error.
pub enum ConfigError {
    /// Missing configuration value.
    Missing(&'static str),
    /// Invalid environment value.
    InvalidEnvironment(String),
    /// Invalid auth mode value.
    InvalidAuthMode(String),
    /// Insecure secret detected.
    InsecureSecret,
    /// Insecure auth mode detected.
    InsecureAuthMode,
    /// Durable storage required.
    DurableRequired,
    /// Connection error.
    Connection(String),
    /// Invalid config file.
    InvalidConfigFile(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Missing(name) => write!(f, "missing required configuration: {}", name),
            ConfigError::InvalidEnvironment(v) => {
                write!(
                    f,
                    "invalid AUM_ENV value: {} (expected development, test, or production)",
                    v
                )
            }
            ConfigError::InvalidAuthMode(v) => {
                write!(
                    f,
                    "invalid AUM_AUTH_MODE value: {} (expected local or oidc)",
                    v
                )
            }
            ConfigError::InsecureSecret => {
                write!(
                    f,
                    "JWT_SECRET must not use the publicly known development fallback value"
                )
            }
            ConfigError::InsecureAuthMode => {
                write!(f, "local authentication is not allowed in production")
            }
            ConfigError::DurableRequired => {
                write!(
                    f,
                    "production startup requires DATABASE_URL (in-memory storage is not allowed)"
                )
            }
            ConfigError::Connection(msg) => write!(f, "database connection failed: {}", msg),
            ConfigError::InvalidConfigFile(msg) => {
                write!(f, "invalid layered config file: {}", msg)
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Insecure fallback secret (rejected in production).
pub const INSECURE_FALLBACK_SECRET: &str = "dev-secret-change-me";

#[derive(serde::Deserialize, Default)]
struct ConfigFile {
    environment: Option<String>,
    auth_mode: Option<String>,
    jwt_secret: Option<String>,
    database_url: Option<String>,
    oidc_issuer: Option<String>,
    oidc_audience: Option<String>,
    provider_timeout_secs: Option<u64>,
    region: Option<String>,
}

impl ConfigFile {
    fn load(path: &std::path::Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| ConfigError::InvalidConfigFile(error.to_string()))?;
        serde_json::from_str(&text)
            .map_err(|error| ConfigError::InvalidConfigFile(error.to_string()))
    }
}

fn nonempty(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn env_or_file(env_name: &str, file_value: Option<String>) -> Option<String> {
    std::env::var(env_name)
        .ok()
        .and_then(nonempty)
        .or(file_value)
}

fn layered_config_file() -> Option<std::path::PathBuf> {
    if let Ok(path) = std::env::var("AUM_CONFIG_FILE") {
        let path = std::path::PathBuf::from(path.trim());
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    for candidate in [".aum/config.json", "aum.config.json"] {
        let path = std::path::PathBuf::from(candidate);
        if path.exists() {
            return Some(path);
        }
    }
    None
}

impl AppConfig {
    /// Layered loading precedence:
    /// 1. explicit environment variables
    /// 2. optional JSON config file (`AUM_CONFIG_FILE` or a discovered default)
    /// 3. built-in defaults
    ///
    /// Build config from layered sources (env + file).
    pub fn from_layered() -> Result<Self, ConfigError> {
        let file = layered_config_file()
            .filter(|path| path.exists())
            .map(|path| ConfigFile::load(&path))
            .transpose()?;

        let environment_raw = env_or_file(
            "AUM_ENV",
            file.as_ref().and_then(|file| file.environment.clone()),
        );
        let environment = match environment_raw.as_deref() {
            None | Some("") | Some("development") => Environment::Development,
            Some("production") => Environment::Production,
            Some("test") => Environment::Test,
            Some(other) => return Err(ConfigError::InvalidEnvironment(other.to_string())),
        };

        let auth_mode_raw = env_or_file(
            "AUM_AUTH_MODE",
            file.as_ref().and_then(|file| file.auth_mode.clone()),
        );
        let auth_mode = match auth_mode_raw.as_deref() {
            Some("oidc") => AuthMode::Oidc,
            Some("local") => AuthMode::Local,
            Some(other) => return Err(ConfigError::InvalidAuthMode(other.to_string())),
            None => {
                if matches!(environment, Environment::Production) {
                    return Err(ConfigError::Missing("AUM_AUTH_MODE"));
                }
                AuthMode::Local
            }
        };

        if matches!(environment, Environment::Production) && matches!(auth_mode, AuthMode::Local) {
            return Err(ConfigError::InsecureAuthMode);
        }

        let oidc_issuer = env_or_file(
            "BIJMANTRA_OIDC_ISSUER",
            file.as_ref().and_then(|file| file.oidc_issuer.clone()),
        );
        let oidc_audience = env_or_file(
            "BIJMANTRA_OIDC_AUDIENCE",
            file.as_ref().and_then(|file| file.oidc_audience.clone()),
        );

        if matches!(auth_mode, AuthMode::Oidc) {
            if oidc_issuer
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .is_none()
            {
                return Err(ConfigError::Missing("BIJMANTRA_OIDC_ISSUER"));
            }
            if oidc_audience
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .is_none()
            {
                return Err(ConfigError::Missing("BIJMANTRA_OIDC_AUDIENCE"));
            }
        }

        let jwt_secret_raw = env_or_file(
            "JWT_SECRET",
            file.as_ref().and_then(|file| file.jwt_secret.clone()),
        );
        let jwt_secret = if matches!(auth_mode, AuthMode::Local) {
            let s = jwt_secret_raw.ok_or(ConfigError::Missing("JWT_SECRET"))?;
            if s.trim().is_empty() {
                return Err(ConfigError::Missing("JWT_SECRET"));
            }
            if s == INSECURE_FALLBACK_SECRET {
                return Err(ConfigError::InsecureSecret);
            }
            s
        } else {
            String::new()
        };

        let database_url = env_or_file(
            "DATABASE_URL",
            file.as_ref().and_then(|file| file.database_url.clone()),
        );

        let provider_timeout_secs = env_or_file(
            "REEVU_PROVIDER_TIMEOUT_SECS",
            file.as_ref()
                .and_then(|file| file.provider_timeout_secs.map(|value| value.to_string())),
        )
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(30);

        let region = env_or_file(
            "AUM_REGION",
            file.as_ref().and_then(|file| file.region.clone()),
        )
        .unwrap_or_else(|| "default".to_string());

        if matches!(environment, Environment::Production) && database_url.is_none() {
            return Err(ConfigError::DurableRequired);
        }

        Ok(Self {
            environment,
            auth_mode,
            jwt_secret,
            database_url,
            provider_timeout_secs,
            region,
        })
    }

    /// Build config from environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_layered()
    }

    /// Whether in-memory stores are allowed.
    pub fn allows_in_memory(&self) -> bool {
        self.database_url.is_none()
    }
}

/// Minimal managed configuration requirements. These are intentionally small
/// and explicit; they provide a seam for policy enforcement without importing
/// Codex's full managed-requirements machinery.
#[derive(Debug, Clone, Default)]
/// Configuration validation requirements.
pub struct ConfigRequirements {
    /// Minimum provider timeout in seconds.
    pub min_provider_timeout_secs: Option<u64>,
    /// Required authentication mode.
    pub required_auth_mode: Option<AuthMode>,
    /// Whether a database is required.
    pub require_database: bool,
}

impl ConfigRequirements {
    /// Build requirements from environment variables.
    pub fn from_env() -> Self {
        Self {
            min_provider_timeout_secs: std::env::var("AUM_REQUIRE_MIN_PROVIDER_TIMEOUT_SECS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok()),
            required_auth_mode: std::env::var("AUM_REQUIRE_AUTH_MODE")
                .ok()
                .and_then(|value| match value.as_str() {
                    "local" => Some(AuthMode::Local),
                    "oidc" => Some(AuthMode::Oidc),
                    _ => None,
                }),
            require_database: std::env::var("AUM_REQUIRE_DATABASE")
                .map(|value| value == "true" || value == "1")
                .unwrap_or(false),
        }
    }

    /// Validate configuration against requirements.
    pub fn validate(&self, config: &AppConfig) -> Result<(), ConfigError> {
        if let Some(minimum) = self.min_provider_timeout_secs
            && config.provider_timeout_secs < minimum
        {
            return Err(ConfigError::InvalidEnvironment(format!(
                "provider timeout {} is below required minimum {}",
                config.provider_timeout_secs, minimum
            )));
        }
        if let Some(required) = self.required_auth_mode
            && config.auth_mode != required
        {
            return Err(ConfigError::InvalidAuthMode(format!(
                "auth mode must be {}",
                required.as_str()
            )));
        }
        if self.require_database && config.database_url.is_none() {
            return Err(ConfigError::DurableRequired);
        }
        Ok(())
    }
}
