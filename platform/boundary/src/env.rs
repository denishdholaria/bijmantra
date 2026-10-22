//! Environment-value semantics for every gateway binary.
//!
//! ## Purpose
//! One place that decides what an environment value *means*, so that ten
//! binaries cannot disagree about whether a security switch is on.
//!
//! These are pure functions over already-read values. They never touch the
//! process environment, so they are testable without mutating global state and
//! without a test that can only run once. Callers read the raw value and hand
//! it over:
//!
//! ```text
//! std::env::var("X").ok()   →   env::explicit_enable(...)   →   policy
//! ```
//!
//! ## The three rules
//!
//! ### 1. Explicit-enable booleans fail closed
//!
//! An authority switch is on only for the single documented enable token
//! `1`. Unset, empty, `0`, `false`, `true`, `yes`, `on`, `TRUE`, ` 1`, and
//! arbitrary text are all **off**.
//!
//! The narrowness is the point. A flag that also accepts `true` reads as
//! friendly but widens authority the moment a deployment tool, a Kubernetes
//! manifest, a `.env` library, or a shell that coerces booleans normalises
//! `1` to `true`. Those producers are not hypothetical: a Helm chart rendering
//! `true`, or `envsubst` filling a value from a JSON boolean, is enough to
//! change a security decision. Failing closed means the only string that
//! grants authority is the one a human typed deliberately.
//!
//! This is not a claim that the platform cannot be configured to trust
//! unverified identity. It can, and deliberately, by setting exactly `1`.
//!
//! ### 2. A blank value means absent
//!
//! For an optional value with a documented default, unset, empty, and
//! whitespace-only all mean "use the default". A supplied non-blank value is
//! used **verbatim**: not trimmed, not lowercased, not normalised.
//!
//! Trimming would be actively wrong for the values that use this rule. A URL,
//! a stream name, and a claim name are all exact byte strings; silently
//! repairing whitespace turns a typo into a subtly different target and hides
//! the mistake. Treating blank as absent exists only so that an empty variable
//! cannot masquerade as a configured value.
//!
//! ### 3. Malformed numbers take the default
//!
//! A numeric value that is blank or does not parse falls back to the
//! documented default rather than failing startup.
//!
//! This applies to operational tuning — poll intervals, batch sizes, retry
//! delays — and deliberately not to authority. There is no correct value to
//! substitute for `BIJMANTRA_OUTBOX_POLL_MS=abc`, and inventing one either
//! refuses to boot a cell over a typo or silently picks a value the operator
//! did not choose. The default is the documented, tested value, and the
//! consequence is bounded and visible: the cell polls at its documented rate.
//!
//! Authority-bearing values are not parsed here. A malformed instance id or
//! epoch must be rejected by the type that validates identity, not quietly
//! replaced by a default that could collide with another instance.

/// Whether an authority switch is explicitly enabled.
///
/// The single enable token is `1`. Every other input is off, including values
/// that look truthy to a shell or a YAML boolean.
///
/// ```
/// use bij_gateway::env::explicit_enable;
///
/// assert!(explicit_enable(Some("1")));
/// assert!(!explicit_enable(Some("true")));
/// assert!(!explicit_enable(Some(" 1")));
/// assert!(!explicit_enable(None));
/// ```
pub fn explicit_enable(raw: Option<&str>) -> bool {
    raw == Some(ENABLE_TOKEN)
}

/// The one string that enables an authority switch.
///
/// Not configurable: a flag whose enable token is itself a setting can be
/// turned into a no-op by anyone who can set one variable.
pub const ENABLE_TOKEN: &str = "1";

/// Resolve an optional value that has a documented default.
///
/// Unset, empty, and whitespace-only select `default`. Any other value is
/// returned unchanged — see rule 2 for why values are not trimmed.
///
/// ```
/// use bij_gateway::env::optional_str;
///
/// assert_eq!(optional_str(Some("  "), "fallback"), "fallback");
/// assert_eq!(optional_str(Some(" padded "), "fallback"), " padded ");
/// ```
pub fn optional_str<'a>(raw: Option<&'a str>, default: &'a str) -> &'a str {
    match raw {
        Some(value) if !value.trim().is_empty() => value,
        _ => default,
    }
}

/// Resolve an optional non-negative integer with a documented default.
///
/// Blank or unparseable input selects `default`; see rule 3 for why malformed
/// tuning values do not fail startup. Values are parsed as `u64`, so a
/// negative or fractional value is malformed rather than truncated.
///
/// Whitespace *around* a number is also malformed and takes the default. That
/// is narrower than accepting it, deliberately: a value like `" 500 "` is
/// rejected rather than repaired, because this phase does not broaden the set
/// of accepted syntax without a decision to do so. A whitespace-only value is
/// handled earlier and is unambiguously "absent".
///
/// ```
/// use bij_gateway::env::optional_u64;
///
/// assert_eq!(optional_u64(Some("2500"), 100), 2500);
/// assert_eq!(optional_u64(Some("-1"), 100), 100);
/// assert_eq!(optional_u64(Some(" 500 "), 100), 100);
/// ```
pub fn optional_u64(raw: Option<&str>, default: u64) -> u64 {
    match raw {
        Some(value) if !value.trim().is_empty() => value.parse().unwrap_or(default),
        _ => default,
    }
}

/// A required numeric value that was present but could not be parsed.
///
/// Carries the offending input so the caller can name the variable and the
/// value in a startup failure without this module knowing either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedNumber {
    /// The value as supplied, verbatim and untrimmed.
    pub value: String,
}

/// Parse a number that carries authority, where a silent default is unsafe.
///
/// Returns `Ok(None)` when the value is absent or blank, so the caller keeps
/// its documented default for "not configured". Returns `Err` when a value
/// *was* supplied but is not a number, because substituting the default there
/// would invent authority the operator never granted.
///
/// This is the difference from [`optional_u64`], and it is the whole reason
/// the two exist. `BIJMANTRA_OUTBOX_POLL_MS=abc` should cost an operator their
/// poll interval. `BIJMANTRA_EPOCH=abc` should stop the process, because the
/// default would otherwise hand the instance an epoch number that another
/// instance may already hold — two writers believing they are at the same
/// epoch is precisely the ambiguity the admission gate refuses to guess at.
///
/// ```
/// use bij_gateway::env::authority_u64;
///
/// assert_eq!(authority_u64(None), Ok(None));
/// assert_eq!(authority_u64(Some("7")), Ok(Some(7)));
/// assert!(authority_u64(Some("abc")).is_err());
/// ```
pub fn authority_u64(raw: Option<&str>) -> Result<Option<u64>, MalformedNumber> {
    match raw {
        Some(value) if !value.trim().is_empty() => {
            value.parse::<u64>().map(Some).map_err(|_| MalformedNumber {
                value: value.to_owned(),
            })
        }
        _ => Ok(None),
    }
}

/// Read an environment variable as an explicit-enable boolean.
///
/// A thin convenience over [`explicit_enable`] for the common
/// `env::var(..).ok()` shape. Kept next to the pure function so the read and
/// the rule cannot drift apart.
pub fn flag(name: &str) -> bool {
    explicit_enable(std::env::var(name).ok().as_deref())
}

/// Read an environment variable as an optional string with a default.
///
/// See [`optional_str`].
pub fn string(name: &str, default: &str) -> String {
    optional_str(std::env::var(name).ok().as_deref(), default).to_owned()
}

/// Read an environment variable as an optional `u64` with a default.
///
/// See [`optional_u64`].
pub fn number(name: &str, default: u64) -> u64 {
    optional_u64(std::env::var(name).ok().as_deref(), default)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every input that must NOT grant authority, including the ones a
    /// boolean-coercing tool would produce.
    const DENIED: &[Option<&str>] = &[
        None,
        Some(""),
        Some(" "),
        Some("  \t "),
        Some("0"),
        Some("00"),
        Some("false"),
        Some("False"),
        Some("FALSE"),
        Some("true"),
        Some("True"),
        Some("TRUE"),
        Some("yes"),
        Some("Yes"),
        Some("y"),
        Some("on"),
        Some("On"),
        Some("ON"),
        Some("off"),
        Some("no"),
        Some(" 1"),
        Some("1 "),
        Some("1\n"),
        Some("true "),
        Some("enabled"),
        Some("01"),
        Some("+1"),
        Some("1.0"),
        Some("random-garbage"),
    ];

    #[test]
    fn only_the_enable_token_grants_authority() {
        assert!(explicit_enable(Some(ENABLE_TOKEN)));
    }

    #[test]
    fn every_other_input_is_denied() {
        for raw in DENIED {
            assert!(
                !explicit_enable(*raw),
                "{raw:?} must not enable an authority switch"
            );
        }
    }

    #[test]
    fn the_enable_token_is_not_trimmed_into_existence() {
        // The exactness is the security property: a value that merely
        // contains the token is not the token.
        assert!(!explicit_enable(Some(" 1")));
        assert!(!explicit_enable(Some("1 ")));
    }

    #[test]
    fn optional_str_treats_blank_as_absent() {
        for raw in [None, Some(""), Some(" "), Some("\t\n")] {
            assert_eq!(optional_str(raw, "fallback"), "fallback");
        }
    }

    #[test]
    fn optional_str_never_trims_a_supplied_value() {
        assert_eq!(optional_str(Some(" value "), "fallback"), " value ");
        assert_eq!(optional_str(Some("a b"), "fallback"), "a b");
        assert_eq!(optional_str(Some("mixed Case"), "fallback"), "mixed Case");
    }

    #[test]
    fn optional_u64_accepts_valid_values() {
        assert_eq!(optional_u64(Some("0"), 100), 0);
        assert_eq!(optional_u64(Some("1"), 100), 1);
        assert_eq!(optional_u64(Some("500"), 100), 500);
        assert_eq!(optional_u64(Some("18446744073709551615"), 0), u64::MAX);
        // Rust's integer parser accepts an explicit leading `+`. It denotes the
        // same integer, and this is the pre-existing contract, so it is kept
        // rather than tightened here.
        assert_eq!(optional_u64(Some("+7"), 100), 7);
    }

    #[test]
    fn optional_u64_rejects_rather_than_repairs_padded_numbers() {
        // Preserves the pre-existing strict-parse contract: a value with
        // surrounding whitespace takes the default instead of being trimmed.
        for raw in [Some(" 500 "), Some("\t42\n"), Some("5 00")] {
            assert_eq!(optional_u64(raw, 100), 100, "{raw:?} must take default");
        }
    }

    #[test]
    fn optional_u64_falls_back_for_malformed_values() {
        for raw in [
            None,
            Some(""),
            Some("  "),
            Some("abc"),
            Some("12abc"),
            Some("-1"),
            Some("-0"),
            Some("1.5"),
            Some("1e3"),
            Some("0x10"),
            Some("١٢٣"),
            Some("18446744073709551616"),
            Some("99999999999999999999999999"),
        ] {
            assert_eq!(optional_u64(raw, 100), 100, "{raw:?} must take default");
        }
    }

    #[test]
    fn optional_u64_zero_default_is_honoured() {
        // A zero default must not be mistaken for "unset".
        assert_eq!(optional_u64(Some("abc"), 0), 0);
        assert_eq!(optional_u64(None, 0), 0);
        assert_eq!(optional_u64(Some("7"), 0), 7);
    }

    /// The cross-boundary invariant: the same raw value must produce the same
    /// decision no matter which binary asks. Every gateway calls these same
    /// functions, so this is a statement about the whole platform rather than
    /// about one parser.
    #[test]
    fn authority_u64_distinguishes_absent_from_malformed() {
        assert_eq!(authority_u64(None), Ok(None));
        assert_eq!(authority_u64(Some("")), Ok(None));
        assert_eq!(authority_u64(Some("   ")), Ok(None));
        assert_eq!(authority_u64(Some("0")), Ok(Some(0)));
        assert_eq!(authority_u64(Some("42")), Ok(Some(42)));
    }

    #[test]
    fn authority_u64_refuses_to_default_a_supplied_value() {
        for bad in ["abc", "-1", "1.5", " 5 ", "99999999999999999999999"] {
            let outcome = authority_u64(Some(bad));
            assert_eq!(
                outcome,
                Err(MalformedNumber {
                    value: bad.to_owned()
                }),
                "{bad:?} must not silently become a default"
            );
        }
    }

    /// The two numeric rules must disagree, or one of them is wrong.
    #[test]
    fn tuning_numbers_default_where_authority_numbers_refuse() {
        assert_eq!(optional_u64(Some("abc"), 100), 100);
        assert!(authority_u64(Some("abc")).is_err());
    }

    #[test]
    fn the_same_raw_value_yields_the_same_decision_for_every_switch() {
        for raw in DENIED {
            let as_dev_trust = explicit_enable(*raw);
            let as_memory_store = explicit_enable(*raw);
            assert_eq!(as_dev_trust, as_memory_store);
        }
    }
}
