//! Pure-integer fixed-point thermal-time GDD kernel (`thermal-time-gdd-1`).
//!
//! ## Purpose
//! The validated numerical heart of the compute cell's first method family.
//! All arithmetic is integer milli-degrees; there is no float anywhere in
//! this module, so recomputation of stored inputs reproduces stored results
//! bit-for-bit on any platform. That property is the cell's drift detector:
//! no tolerance band is needed because there is nothing to tolerate.
//!
//! ## Semantics (frozen with the kernel version)
//!
//! McMaster-Wilhelm (`mcmaster-wilhelm`): for each day,
//! `daily = max(0, mean − base)` where `mean = (tmax' + tmin) / 2` with
//! integer division truncating toward zero, `tmax' = min(tmax, cap)` when an
//! upper cap is supplied, else `tmax' = tmax`.
//!
//! Corn-specific (`corn-specific`): `tmax' = min(tmax, 30000)`,
//! `tmin' = max(tmin, 10000)`, then the same formula with no caller cap
//! (an explicit cap is rejected at the command layer as ambiguous).
//!
//! Totals are the sum of daily values. `days_positive` counts days with a
//! strictly positive contribution; `days_total` counts all validated days.
//!
//! ## Non-responsibilities
//! Input validation bounds (the command layer owns those), persistence,
//! provenance assembly, and every other numerical method (later slices add
//! new kernel modules, never special cases here).

/// Kernel version recorded in every result's provenance.
pub const KERNEL_VERSION: &str = "thermal-time-gdd-1";

/// Fixed caps for the corn-specific method, in milli-degrees Celsius.
pub const CORN_TMAX_CAP_MILLI: i64 = 30_000;
pub const CORN_TMIN_FLOOR_MILLI: i64 = 10_000;

/// Method variants of this kernel version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GddMethod {
    McMasterWilhelm,
    CornSpecific,
}

impl GddMethod {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "mcmaster-wilhelm" => Some(Self::McMasterWilhelm),
            "corn-specific" => Some(Self::CornSpecific),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::McMasterWilhelm => "mcmaster-wilhelm",
            Self::CornSpecific => "corn-specific",
        }
    }
}

/// One validated day in milli-degrees Celsius. Construction is total over
/// the validated range; the command layer enforces bounds and tmax ≥ tmin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GddDay {
    pub tmax_milli: i64,
    pub tmin_milli: i64,
}

/// Kernel output: all integers, reproducible bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GddResult {
    pub total_gdd_milli: i64,
    pub days_total: u64,
    pub days_positive: u64,
}

/// Compute thermal time over validated days. Total function over its inputs:
/// no I/O, no randomness, no floats, no panics.
pub fn thermal_time(
    method: GddMethod,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    days: &[GddDay],
) -> GddResult {
    let mut total_gdd_milli: i64 = 0;
    let mut days_positive: u64 = 0;
    for day in days {
        let (tmax, tmin) = match method {
            GddMethod::McMasterWilhelm => {
                let capped = match upper_cap_milli {
                    Some(cap) => day.tmax_milli.min(cap),
                    None => day.tmax_milli,
                };
                (capped, day.tmin_milli)
            }
            GddMethod::CornSpecific => (
                day.tmax_milli.min(CORN_TMAX_CAP_MILLI),
                day.tmin_milli.max(CORN_TMIN_FLOOR_MILLI),
            ),
        };
        // Integer division truncates toward zero; both operands are
        // non-negative in practice, and the formula is frozen either way.
        let mean = (tmax + tmin) / 2;
        let daily = (mean - base_temp_milli).max(0);
        total_gdd_milli += daily;
        if daily > 0 {
            days_positive += 1;
        }
    }
    GddResult {
        total_gdd_milli,
        days_total: days.len() as u64,
        days_positive,
    }
}

/// Default assumptions recorded when the caller supplies none. Non-empty by
/// construction: a result without assumptions is a contract violation.
pub const DEFAULT_ASSUMPTIONS: &str = "thermal-time-gdd-1 default assumptions: fixed-point milli-degree integer arithmetic; tmax >= tmin enforced per day; mcmaster-wilhelm applies the caller upper cap to tmax only; corn-specific fixes tmax cap 30000 and tmin floor 10000 milli-degrees and rejects caller caps; daily values truncate toward zero on odd sums; uncertainty null means deterministic-exact.";

#[cfg(test)]
mod tests {
    use super::*;

    fn day(tmax: i64, tmin: i64) -> GddDay {
        GddDay {
            tmax_milli: tmax,
            tmin_milli: tmin,
        }
    }

    #[test]
    fn mcmaster_wilhelm_hand_computed_vector() {
        // Base 10C. Day 1: mean (25+15)/2 = 20 -> 10. Day 2: mean
        // (8+2)/2 = 5 -> max(0, 5-10) = 0. Day 3: mean (30+20)/2 = 25
        // -> 15. Total 25000 milli, 2 positive of 3 days.
        let result = thermal_time(
            GddMethod::McMasterWilhelm,
            10_000,
            None,
            &[day(25_000, 15_000), day(8_000, 2_000), day(30_000, 20_000)],
        );
        assert_eq!(
            result,
            GddResult {
                total_gdd_milli: 25_000,
                days_total: 3,
                days_positive: 2,
            }
        );
    }

    #[test]
    fn upper_cap_applies_to_tmax_only() {
        // Cap 28C: tmax 35 -> 28, mean (28+20)/2 = 24 -> 14.
        let result = thermal_time(
            GddMethod::McMasterWilhelm,
            10_000,
            Some(28_000),
            &[day(35_000, 20_000)],
        );
        assert_eq!(result.total_gdd_milli, 14_000);
        assert_eq!(result.days_positive, 1);
    }

    #[test]
    fn corn_specific_uses_fixed_caps() {
        // tmax 35 -> 30, tmin 5 -> 10: mean (30+10)/2 = 20 -> 10.
        let result = thermal_time(GddMethod::CornSpecific, 10_000, None, &[day(35_000, 5_000)]);
        assert_eq!(result.total_gdd_milli, 10_000);
        // Within caps it agrees with uncapped McMaster-Wilhelm.
        let plain = thermal_time(
            GddMethod::McMasterWilhelm,
            10_000,
            None,
            &[day(25_000, 15_000)],
        );
        let corn = thermal_time(
            GddMethod::CornSpecific,
            10_000,
            None,
            &[day(25_000, 15_000)],
        );
        assert_eq!(plain, corn);
    }

    #[test]
    fn odd_sum_truncation_is_deterministic() {
        // mean (20001+20000)/2 = 20000 (truncated), minus base 10000 -> 10000.
        let first = thermal_time(
            GddMethod::McMasterWilhelm,
            10_000,
            None,
            &[day(20_001, 20_000)],
        );
        let second = thermal_time(
            GddMethod::McMasterWilhelm,
            10_000,
            None,
            &[day(20_001, 20_000)],
        );
        assert_eq!(first.total_gdd_milli, 10_000);
        assert_eq!(first, second);
    }

    #[test]
    fn empty_input_yields_zero_totals() {
        let result = thermal_time(GddMethod::McMasterWilhelm, 10_000, None, &[]);
        assert_eq!(
            result,
            GddResult {
                total_gdd_milli: 0,
                days_total: 0,
                days_positive: 0,
            }
        );
    }

    #[test]
    fn unknown_method_name_rejected() {
        assert_eq!(GddMethod::parse("degree-days"), None);
        assert_eq!(GddMethod::parse(""), None);
    }

    #[test]
    fn default_assumptions_nonempty() {
        assert!(!DEFAULT_ASSUMPTIONS.is_empty());
    }
}
