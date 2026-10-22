//! The boundary's single wall-clock read.
//!
//! Every cell boundary needs "now" for two things: stamping the request
//! context, and keying the rate-limit window. Before this module each gateway
//! carried its own private `real_now_secs()`, so the read was duplicated ten
//! times and could drift.
//!
//! ## Relationship to the kernel clock
//!
//! This module no longer defines a clock. `bij_kernel::clock` owns the
//! contract, the production adapter, and the test double; this module is the
//! boundary's use of it. `real_now_secs` is the boundary's convenience entry
//! point and reads through [`bij_kernel::SystemClock`].
//!
//! Runtime behaviour is unchanged: the same `SystemTime` read, and a clock set
//! before the Unix epoch still yields `0` through `unwrap_or_default`.
//!
//! ## Choosing between the two entry points
//!
//! | Caller | Use |
//! | --- | --- |
//! | Production request path, lease renewer | `real_now_secs()` |
//! | A test that must control time | `now_secs(&clock)` with a `TestClock` |
//!
//! `now_secs` exists so a test can substitute time without the production path
//! growing a clock parameter it does not need.

use bij_kernel::clock::{Clock, SystemClock};

/// The production clock instance, shared by every boundary request.
static SYSTEM_CLOCK: SystemClock = SystemClock;

/// Current wall-clock second, for production callers.
///
/// Saturates to `0` if the host clock is earlier than the Unix epoch.
pub fn real_now_secs() -> u64 {
    now_secs(&SYSTEM_CLOCK)
}

/// Current wall-clock second according to `clock`.
///
/// The injection seam. Given a `TestClock` this returns whatever instant the
/// test has set, so time-dependent behaviour — lease expiry, autonomy windows,
/// rate-limit windows — can be exercised without waiting.
pub fn now_secs(clock: &dyn Clock) -> u64 {
    clock.now_secs()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bij_kernel::clock::TestClock;

    use super::{now_secs, real_now_secs};

    #[test]
    fn reads_a_plausible_epoch_second() {
        // Not a correctness oracle for the value, only that the read cannot
        // panic and stays in the range every caller assumes (a u64 second
        // count well past 2020 and well below the u64::MAX/2 lease fixtures).
        let now = real_now_secs();
        assert!(now > 1_577_836_800, "clock reads before 2020: {now}");
        assert!(now < u64::MAX / 2, "clock reads implausibly large: {now}");
    }

    #[test]
    fn is_monotonic_enough_not_to_go_backwards_within_a_process() {
        // Successive reads must not decrease. This is not a clock-correctness
        // claim: it asserts only that repeated calls do not reorder, which is
        // what the rate-limit window arithmetic relies on.
        let first = real_now_secs();
        let second = real_now_secs();
        assert!(second >= first, "{second} < {first}");
    }

    #[test]
    fn injected_clock_controls_the_observed_second() {
        let clock = TestClock::new(1_700_000_000);
        assert_eq!(now_secs(&clock), 1_700_000_000);
        clock.advance(Duration::from_secs(3_600));
        assert_eq!(now_secs(&clock), 1_700_003_600);
    }

    #[test]
    fn production_read_is_the_only_ambient_read() {
        // The seam is real: the production path and an injected path can be
        // driven to different values within one process.
        let clock = TestClock::new(1);
        assert_eq!(now_secs(&clock), 1);
        assert!(real_now_secs() > 1_577_836_800);
    }
}
