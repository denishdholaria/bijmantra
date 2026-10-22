//! Pool construction and the shared reachability probe.
//!
//! Nine gateways and ten test suites each hand-rolled `PgPoolOptions`, with
//! three distinct shapes: the application pool, the narrower outbox-drainer
//! pool, and the test pool. The numbers were literals at each site, so a pool
//! could be widened in one place and left narrow in another with nothing to
//! say so.
//!
//! [`PgPoolConfig`] names the three shapes. Every one of them can be
//! overridden, because a cell with a real reason to differ must be able to say
//! so explicitly rather than by editing a literal.

use std::time::Duration;

use sqlx::postgres::{PgPool, PgPoolOptions};

/// Connection ceiling for the gateway's request-serving pool.
pub const DEFAULT_APP_CONNECTIONS: u32 = 8;
/// Connection ceiling for an outbox drainer, which is a single background task
/// and needs no more than a couple of connections.
pub const DEFAULT_DRAINER_CONNECTIONS: u32 = 2;
/// Connection ceiling for a disposable test pool.
pub const DEFAULT_TEST_CONNECTIONS: u32 = 4;

/// How long to wait for a connection before failing the request.
///
/// A stopped store must fail closed quickly with 503, not leave requests
/// hanging on connection acquisition. This bound was found by the failure
/// campaign: without it an unavailable store turned writes into client timeouts
/// instead of denials.
pub const DEFAULT_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the reachability probe waits before reporting a store as down.
pub const PING_TIMEOUT: Duration = Duration::from_millis(500);

/// Pool sizing, named by role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgPoolConfig {
    pub max_connections: u32,
    pub acquire_timeout: Duration,
}

impl PgPoolConfig {
    /// The request-serving pool used by a gateway.
    pub const fn app() -> Self {
        Self {
            max_connections: DEFAULT_APP_CONNECTIONS,
            acquire_timeout: DEFAULT_ACQUIRE_TIMEOUT,
        }
    }

    /// The pool backing one outbox drainer.
    pub const fn drainer() -> Self {
        Self {
            max_connections: DEFAULT_DRAINER_CONNECTIONS,
            acquire_timeout: DEFAULT_ACQUIRE_TIMEOUT,
        }
    }

    /// The pool used by a disposable test database.
    pub const fn test() -> Self {
        Self {
            max_connections: DEFAULT_TEST_CONNECTIONS,
            acquire_timeout: DEFAULT_ACQUIRE_TIMEOUT,
        }
    }

    /// A configuration with every field stated. Use this when a caller has a
    /// real reason to differ from the defaults.
    pub const fn new(max_connections: u32, acquire_timeout: Duration) -> Self {
        Self {
            max_connections,
            acquire_timeout,
        }
    }

    /// Builder-style override of the connection ceiling.
    pub const fn with_max_connections(mut self, max_connections: u32) -> Self {
        self.max_connections = max_connections;
        self
    }

    /// Builder-style override of the acquisition timeout.
    pub const fn with_acquire_timeout(mut self, acquire_timeout: Duration) -> Self {
        self.acquire_timeout = acquire_timeout;
        self
    }
}

impl Default for PgPoolConfig {
    /// The application pool, because that is what a gateway binary needs unless
    /// it says otherwise.
    fn default() -> Self {
        Self::app()
    }
}

/// Builder for this configuration. Apply further options to the result when a
/// caller needs something this module does not name.
pub fn options(config: PgPoolConfig) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(config.max_connections)
        .acquire_timeout(config.acquire_timeout)
}

/// Connect with an explicit configuration.
pub async fn connect(url: &str, config: PgPoolConfig) -> Result<PgPool, sqlx::Error> {
    options(config).connect(url).await
}

/// Whether the store is reachable, under a bounded probe.
///
/// A readiness probe that can hang is worse than no probe: the gateway would
/// report ready while every request blocked. The bound turns an unreachable
/// store into a fast `false`.
pub async fn ping(pool: &PgPool) -> bool {
    tokio::time::timeout(PING_TIMEOUT, sqlx::query("select 1").execute(pool))
        .await
        .map(|result| result.is_ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_configs_carry_the_documented_numbers() {
        // Pinned because these were literals at twenty call sites before.
        assert_eq!(PgPoolConfig::app().max_connections, 8);
        assert_eq!(PgPoolConfig::app().acquire_timeout, Duration::from_secs(5));
        assert_eq!(PgPoolConfig::drainer().max_connections, 2);
        assert_eq!(PgPoolConfig::test().max_connections, 4);
        for config in [
            PgPoolConfig::app(),
            PgPoolConfig::drainer(),
            PgPoolConfig::test(),
        ] {
            assert_eq!(config.acquire_timeout, Duration::from_secs(5));
        }
    }

    #[test]
    fn default_is_the_application_pool() {
        assert_eq!(PgPoolConfig::default(), PgPoolConfig::app());
    }

    #[test]
    fn the_drainer_pool_is_narrower_than_the_application_pool() {
        // The drainer is one background task. Letting it size itself like the
        // request path would quietly multiply connections.
        assert!(PgPoolConfig::drainer().max_connections < PgPoolConfig::app().max_connections);
    }

    #[test]
    fn every_field_can_be_overridden_explicitly() {
        let custom = PgPoolConfig::app()
            .with_max_connections(3)
            .with_acquire_timeout(Duration::from_millis(250));
        assert_eq!(custom.max_connections, 3);
        assert_eq!(custom.acquire_timeout, Duration::from_millis(250));
        assert_eq!(
            PgPoolConfig::new(1, Duration::from_secs(1)).max_connections,
            1
        );
    }

    #[test]
    fn overriding_one_field_leaves_the_other_alone() {
        let custom = PgPoolConfig::app().with_max_connections(99);
        assert_eq!(custom.acquire_timeout, PgPoolConfig::app().acquire_timeout);
    }
}
