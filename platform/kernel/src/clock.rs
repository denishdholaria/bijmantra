//! Deterministic clock seam owned by the kernel.
//!
//! ## Purpose
//! Give the platform one narrow way to ask what time it is, so that every
//! time-dependent decision that affects authority can be exercised in a test
//! without waiting for real time to pass. Lease expiry, autonomy windows, and
//! admission are the motivating cases.
//!
//! This is a **read seam**, not a timer. It answers exactly one question —
//! what is the current wall-clock second — and nothing else.
//!
//! ## What this is not
//! - **Not a scheduler.** There is no queue, no executor, no wakeup, and no
//!   task runtime. `Clock` answers *what time is it*; Tokio's timers answer
//!   *wake me after this duration*. Those are different problems and stay
//!   separate. Asynchronous timing continues to use Tokio.
//! - **Not ambient state inside the kernel.** `admit_write` still takes an
//!   explicit `RequestContext` carrying `now_secs`. The kernel does not read
//!   a process-global clock while admitting, because a gate that consults
//!   ambient state cannot be replayed against a recorded request.
//! - **Not a general time library.** Only the value the platform's contracts
//!   actually name is exposed.
//!
//! ## Wall-clock versus monotonic
//! These are different quantities and this module exposes only the first.
//!
//! | Quantity | Used for | Supplied by |
//! | --- | --- | --- |
//! | Wall-clock (epoch seconds) | Absolute expiry contracts: `lease_expires_at`, `autonomy_deadline`, request `now_secs` | this module |
//! | Monotonic elapsed time | Durations: timeouts, elapsed operation time, retry backoff, shutdown deadlines | `std::time::Instant`, or a future kernel monotonic seam |
//!
//! The split is deliberate and follows the contract, not convenience. A lease
//! that expires at an absolute instant cannot be expressed in elapsed time, and
//! an elapsed budget cannot be expressed in epoch seconds — a system clock step
//! makes an epoch difference meaningless as a duration.
//!
//! Monotonic support is deliberately **absent** rather than premature. No
//! architectural boundary in the platform currently needs the kernel to supply
//! elapsed time; the one production site that does measure elapsed time reads
//! `Instant` locally. When a boundary actually requires it, it should be added
//! as a separate, explicitly named accessor on a separate concept — not folded
//! into `now_secs` behind a unit flag.
//!
//! ## Units
//! [`Clock::now_secs`] returns **whole seconds since the Unix epoch**
//! (`1970-01-01T00:00:00Z`). Sub-second precision is discarded, which matches
//! every current consumer: leases, autonomy windows, and the request context
//! all carry `u64` seconds. Consumers that need milliseconds or nanoseconds
//! should not multiply this value; they should read the source they need
//! directly and accept that their timestamp is not kernel-supplied.
//!
//! ## Failure semantics
//! A system clock set before the Unix epoch has no representable value in this
//! API. [`SystemClock`] returns `0` in that case, matching the boundary's
//! pre-existing `duration_since(UNIX_EPOCH).unwrap_or_default()` behaviour
//! exactly, so introducing this seam does not alter runtime behaviour on a
//! skewed host.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Source of current wall-clock time, in whole seconds since the Unix epoch.
///
/// Implementations must be cheap, non-blocking, and free of I/O. `Sync` is
/// required because a single clock is shared across request-handling tasks.
pub trait Clock: Send + Sync {
    /// Current wall-clock time as whole seconds since the Unix epoch.
    ///
    /// The value is advisory: it is a sample of the host clock taken when
    /// called, and it may move backwards if the host clock is adjusted. It is
    /// **not** monotonic and must not be used to measure elapsed duration.
    fn now_secs(&self) -> u64;
}

/// The production clock, reading the host system clock.
///
/// The single approved adapter from the platform to ambient time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemClock;

impl Clock for SystemClock {
    // The single approved ambient-time read in the platform. `disallowed-methods`
    // in platform/clippy.toml denies `SystemTime::now` everywhere else, so
    // this adapter is named here rather than in a counted baseline: a second
    // clock read has to either take this exemption deliberately or fail to
    // compile.
    #[expect(
        clippy::disallowed_methods,
        reason = "This module is the platform's single approved clock adapter. Every other module reads time through RequestContext."
    )]
    fn now_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since_epoch| since_epoch.as_secs())
            .unwrap_or_default()
    }
}

/// A clock that only moves when a test tells it to.
///
/// Constructed at a fixed instant, advanced explicitly. A test that needs a
/// lease to expire advances the clock; it does not sleep and it does not read
/// the host clock, so the result is identical on every machine and every run.
///
/// Interior mutability (`AtomicU64` with relaxed ordering) lets one clock be
/// shared by reference across tasks and threads while remaining advanced from
/// a test's coordinating thread. Relaxed ordering is sufficient: the value is a
/// single independent counter, and every consumer needs only eventual
/// visibility of the new instant, never ordering against other memory.
#[derive(Debug)]
pub struct TestClock {
    now_secs: AtomicU64,
}

impl TestClock {
    /// A clock pinned at `start_secs` seconds since the Unix epoch.
    pub fn new(start_secs: u64) -> Self {
        Self {
            now_secs: AtomicU64::new(start_secs),
        }
    }

    /// A clock pinned at a fixed, arbitrary instant.
    ///
    /// Preferred over [`TestClock::new`] when a test only needs *a* stable
    /// timestamp, so that no test depends on a real-world date.
    pub fn at_far_past() -> Self {
        Self::new(1_000_000_000)
    }

    /// Move the clock forward by `duration`, saturating at `u64::MAX`.
    ///
    /// Saturates rather than wraps, so advancing past the representable range
    /// yields a maximally expired instant instead of a young one.
    pub fn advance(&self, duration: Duration) {
        self.advance_secs(duration.as_secs());
    }

    /// Move the clock forward by `seconds`, saturating at `u64::MAX`.
    ///
    /// Saturates rather than wrapping, so advancing past the representable
    /// range yields a maximally expired instant instead of a young one. A
    /// plain `fetch_add` would wrap to a small value and silently un-expire
    /// every lease, so the update is a compare-and-swap loop.
    pub fn advance_secs(&self, seconds: u64) {
        let mut current = self.now_secs.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_add(seconds);
            match self.now_secs.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(observed) => current = observed,
            }
        }
    }

    /// Move the clock forward to exactly `seconds`, if that is later.
    ///
    /// A no-op when `seconds` is not in the future, so a test can never
    /// accidentally rewind time and make a previously expired lease valid
    /// again. This is the ergonomic way to land exactly on a contract
    /// boundary, such as `advance_to(lease_expires_at)`.
    pub fn advance_to(&self, seconds: u64) {
        let mut current = self.now_secs.load(Ordering::Relaxed);
        while seconds > current {
            match self.now_secs.compare_exchange_weak(
                current,
                seconds,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(observed) => current = observed,
            }
        }
    }
}

impl Clock for TestClock {
    fn now_secs(&self) -> u64 {
        self.now_secs.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_700_000_000;

    #[test]
    fn test_clock_reports_its_construction_instant() {
        assert_eq!(TestClock::new(T0).now_secs(), T0);
        assert_eq!(TestClock::at_far_past().now_secs(), 1_000_000_000);
    }

    #[test]
    fn test_clock_advances_by_duration() {
        let clock = TestClock::new(T0);
        clock.advance(Duration::from_secs(30));
        assert_eq!(clock.now_secs(), T0 + 30);
    }

    #[test]
    fn test_clock_advances_by_seconds() {
        let clock = TestClock::new(T0);
        clock.advance_secs(45);
        assert_eq!(clock.now_secs(), T0 + 45);
    }

    #[test]
    fn test_clock_handles_repeated_advances_as_a_sum() {
        let clock = TestClock::new(T0);
        clock.advance_secs(1);
        clock.advance(Duration::from_secs(2));
        clock.advance_secs(3);
        assert_eq!(clock.now_secs(), T0 + 6);
    }

    #[test]
    fn test_clock_is_only_observable_after_advancing() {
        let clock = TestClock::new(T0);
        let before = clock.now_secs();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(clock.now_secs(), before);
    }

    #[test]
    fn test_clock_never_rewinds() {
        let clock = TestClock::new(T0);
        clock.advance_to(T0 - 1);
        assert_eq!(clock.now_secs(), T0);
        clock.advance_to(T0 + 10);
        assert_eq!(clock.now_secs(), T0 + 10);
        clock.advance_to(T0 + 5);
        assert_eq!(clock.now_secs(), T0 + 10);
    }

    #[test]
    fn test_clock_saturates_instead_of_wrapping() {
        let clock = TestClock::new(u64::MAX - 1);
        clock.advance_secs(10);
        assert_eq!(clock.now_secs(), u64::MAX);
    }

    #[test]
    fn test_clock_is_shareable_across_threads() {
        let clock = std::sync::Arc::new(TestClock::new(T0));
        let writer = std::sync::Arc::clone(&clock);
        let handle = std::thread::spawn(move || writer.advance_secs(5));
        handle.join().unwrap();
        assert_eq!(clock.now_secs(), T0 + 5);
    }

    #[test]
    fn test_clock_usable_as_a_trait_object() {
        let clock: Box<dyn Clock> = Box::new(TestClock::new(T0));
        assert_eq!(clock.now_secs(), T0);
    }

    #[test]
    // This test asserts that SystemClock agrees with the host, so reading the
    // host is the measurement rather than a violation. It is the only test in
    // the workspace permitted to sample ambient time directly.
    #[expect(
        clippy::disallowed_methods,
        reason = "The subject of this test is the agreement between SystemClock and the host clock, so both sides of the comparison must read the host."
    )]
    fn system_clock_agrees_with_the_host_epoch_conversion() {
        let before = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("host clock is after the epoch")
            .as_secs();
        let observed = SystemClock.now_secs();
        let after = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("host clock is after the epoch")
            .as_secs();
        assert!(
            observed >= before && observed <= after,
            "SystemClock {observed} outside [{before}, {after}]"
        );
    }

    #[test]
    fn system_clock_tracks_real_elapsed_time() {
        let clock = SystemClock;
        let start = clock.now_secs();
        std::thread::sleep(Duration::from_millis(1100));
        assert!(clock.now_secs() > start);
    }
}
