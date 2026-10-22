//! Boundary rate limiting.
//!
//! A fixed-window limiter keyed by (client address, method): small memory,
//! deterministic rejection, no cross-request coordination. The window map is
//! bounded by eviction — stale buckets are dropped on access once the map
//! exceeds its cap, so an address flood cannot grow memory without limit.
//!
//! This is a per-instance boundary guard against accidental and abusive load;
//! it is not a policy engine and not distributed.

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy)]
pub struct RateLimitPolicy {
    pub window_secs: u64,
    pub max_per_window: u64,
}

impl Default for RateLimitPolicy {
    fn default() -> Self {
        Self {
            window_secs: 60,
            max_per_window: 120,
        }
    }
}

const MAX_BUCKETS: usize = 4_096;

#[derive(Debug, Default)]
pub struct RateLimiter {
    policy: Mutex<RateLimitPolicy>,
    buckets: Mutex<HashMap<String, (u64, u64)>>,
}

impl RateLimiter {
    pub fn new(policy: RateLimitPolicy) -> Self {
        Self {
            policy: Mutex::new(policy),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` when the request is admitted, or `false` when the
    /// window budget for this key is exhausted (the caller maps it to 429).
    pub fn check(&self, key: &str, now_secs: u64) -> bool {
        let policy = *self.policy.lock().unwrap();
        let mut buckets = self.buckets.lock().unwrap();
        if buckets.len() >= MAX_BUCKETS {
            buckets.retain(|_, (window, _)| now_secs.saturating_sub(*window) < policy.window_secs);
        }
        let window = now_secs / policy.window_secs;
        let entry = buckets.entry(key.to_owned()).or_insert((window, 0));
        if entry.0 != window {
            *entry = (window, 0);
        }
        if entry.1 >= policy.max_per_window {
            return false;
        }
        entry.1 += 1;
        true
    }

    pub fn bucket_count(&self) -> usize {
        self.buckets.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_within_window_and_rejects_beyond() {
        let limiter = RateLimiter::new(RateLimitPolicy {
            window_secs: 60,
            max_per_window: 3,
        });
        assert!(limiter.check("ip.a", 100));
        assert!(limiter.check("ip.a", 100));
        assert!(limiter.check("ip.a", 100));
        assert!(!limiter.check("ip.a", 100));
        // A different key has its own budget.
        assert!(limiter.check("ip.b", 100));
    }

    #[test]
    fn window_rollover_resets_the_budget() {
        let limiter = RateLimiter::new(RateLimitPolicy {
            window_secs: 60,
            max_per_window: 1,
        });
        assert!(limiter.check("ip.a", 100));
        assert!(!limiter.check("ip.a", 100));
        assert!(limiter.check("ip.a", 120));
    }

    #[test]
    fn bucket_map_stays_bounded_under_key_flood() {
        let limiter = RateLimiter::new(RateLimitPolicy {
            window_secs: 60,
            max_per_window: 1,
        });
        for index in 0..(MAX_BUCKETS * 2) {
            let _ = limiter.check(&format!("ip.{index}"), 100);
        }
        assert!(limiter.bucket_count() <= MAX_BUCKETS);
    }
}
