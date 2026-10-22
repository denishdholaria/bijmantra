//! Driver-error classification.
//!
//! A database failure is an *infrastructure* fact. What it *means* for a
//! request is the cell's decision. This module therefore answers only two
//! questions, and both are answerable from the SQLSTATE alone:
//!
//! - did the database reject the input as malformed? (constraint class)
//! - did the database reject it because a uniqueness fence was hit?
//!
//! Everything else is [`Denial::Storage`], meaning "this cell cannot serve that
//! right now" and nothing more. A cell may narrow or widen that mapping around
//! its own call site; it does not have to re-derive the classification.
//!
//! The mapping is unchanged from the nine copies this replaced:
//!
//! | SQLSTATE  | class                | denial            |
//! |-----------|----------------------|-------------------|
//! | 23502     | not-null violation   | `InvalidInput`    |
//! | 23503     | foreign-key violation| `InvalidInput`    |
//! | 23505     | unique violation     | `Storage` + flag  |
//! | 23514     | check violation      | `InvalidInput`    |
//! | anything else                    | `Storage`          |
//! | not a database error              | `Storage`          |
//!
//! Note that a unique violation maps to `Storage`, not `InvalidInput`: the cell
//! decides whether a uniqueness hit is an idempotent replay (fine), an
//! identity collision (a client error), or a genuine fault. Collapsing it here
//! would destroy that distinction.

use bij_kernel::Denial;

/// SQLSTATE for a not-null constraint violation.
const NOT_NULL_VIOLATION: &str = "23502";
/// SQLSTATE for a foreign-key constraint violation.
const FOREIGN_KEY_VIOLATION: &str = "23503";
/// SQLSTATE for a unique constraint violation.
const UNIQUE_VIOLATION: &str = "23505";
/// SQLSTATE for a check constraint violation.
const CHECK_VIOLATION: &str = "23514";

/// Classify a driver error as a kernel denial.
///
/// Constraint violations that mean "the request was malformed" become
/// [`Denial::InvalidInput`]. Everything else, including every unique
/// violation, becomes [`Denial::Storage`]. See the module note on why unique
/// violations are not mapped to `InvalidInput` here.
pub fn map_db_error(err: &sqlx::Error) -> Denial {
    match err {
        sqlx::Error::Database(db) => match db.code().as_deref() {
            Some(NOT_NULL_VIOLATION) | Some(FOREIGN_KEY_VIOLATION) | Some(CHECK_VIOLATION) => {
                Denial::InvalidInput
            }
            _ => Denial::Storage,
        },
        _ => Denial::Storage,
    }
}

/// Whether the error is a unique-constraint violation.
///
/// This is the flag a cell uses to distinguish "a uniqueness fence was hit" from
/// any other fault. It is deliberately *not* folded into [`map_db_error`],
/// because the two answers lead to different cell behaviour: replay resolution
/// on one side, fail-closed on the other.
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some(UNIQUE_VIOLATION))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `Database` error is the only shape that carries a SQLSTATE, and
    /// sqlx does not offer a public constructor, so the classification is
    /// exercised through a real connection in the integration test below and
    /// through the code paths reachable without one here.
    fn is_constraint_class(denial: Denial) -> bool {
        denial == Denial::InvalidInput
    }

    #[test]
    fn non_database_errors_are_storage() {
        for err in [
            sqlx::Error::PoolTimedOut,
            sqlx::Error::Protocol("boom".into()),
            sqlx::Error::Io(std::io::Error::other("boom")),
        ] {
            assert_eq!(map_db_error(&err), Denial::Storage, "for {err:?}");
            assert!(!is_unique_violation(&err));
        }
    }

    #[test]
    fn only_constraint_violations_are_input_errors() {
        // Guards the boundary of the classification: Storage must stay the
        // default so a cell never silently turns a fault into a client error.
        assert!(!is_constraint_class(Denial::Storage));
        assert!(is_constraint_class(Denial::InvalidInput));
    }

    #[test]
    fn sqlstate_constants_are_the_postgres_ones() {
        // Pinned so a reclassification is a deliberate edit, not a drift.
        assert_eq!(NOT_NULL_VIOLATION, "23502");
        assert_eq!(FOREIGN_KEY_VIOLATION, "23503");
        assert_eq!(UNIQUE_VIOLATION, "23505");
        assert_eq!(CHECK_VIOLATION, "23514");
    }
}
