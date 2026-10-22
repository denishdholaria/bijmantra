//! Transaction mechanics and the idempotent commit outcome.
//!
//! ## The commit contract
//!
//! Every cell commits through the same shape: one transaction resolves the
//! idempotency key, writes the domain row, writes the audit row, and appends the
//! outbox event. It then reports one of two outcomes, and those two outcomes
//! mean the same thing in every cell:
//!
//! - `Applied` — first observation of the key; the effect was written,
//! - `Replayed` — an identical effect already exists; nothing new was written.
//!
//! Nine cells declared this enum separately, two of them monomorphic over their
//! own record type. The variants and their meaning are identical, so the generic
//! form lives here. The *type inside* stays the cell's, which is the point:
//! `CommitOutcome<AccessionEntry>` is still the germplasm cell's outcome.
//!
//! ## What is not here
//!
//! No cell's queries, no transaction *meaning*. [`set_tenant`] and
//! [`finish_tx`] are the two mechanical steps around domain SQL; the domain
//! statements between them remain the cell's own.

use bij_kernel::Denial;
use sqlx::Transaction;
use sqlx::postgres::Postgres;

/// Set the tenant on this transaction's session.
///
/// # Security boundary
///
/// This is defense in depth, not authorization. It sets a session variable and
/// trusts its caller completely: any code holding a transaction can set any
/// tenant. Its only value is that a query which forgets its `tenant_id` predicate
/// still cannot read another tenant's rows, because the policy filters on this
/// value and the predicate and the policy must agree.
///
/// It is never a substitute for the kernel admission gate, and a caller must not
/// treat a successful call as evidence that a request was admitted. The
/// intended order is
///
/// ```text
/// HTTP identity -> kernel admission -> cell operation -> database tenant context
/// ```
///
/// The setting is transaction-local (`set_config(..., true)`), so it cannot leak
/// to the next transaction on a pooled connection.
pub async fn set_tenant(tx: &mut Transaction<'_, Postgres>, tenant: &str) -> Result<(), Denial> {
    // The setting name stays a SQL literal, as it was in every cell: it is a
    // constant of the RLS contract, and binding it would only obscure the
    // agreement between this write and the policies that read it.
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant)
        .execute(&mut **tx)
        .await
        .map_err(|error| crate::errors::map_db_error(&error))?;
    Ok(())
}

/// Commit, mapping any failure to [`Denial::Storage`].
///
/// A commit failure means the effect is unknown, not absent. It is deliberately
/// never reported as success and never retried here; the cell decides.
pub async fn finish_tx(tx: Transaction<'_, Postgres>) -> Result<(), Denial> {
    tx.commit().await.map_err(|_| Denial::Storage)
}

/// Escape the LIKE metacharacters in a user-supplied search term.
///
/// Without this a caller-supplied `%` silently widens a literal search into a
/// full scan, which is both wrong and a cheap denial-of-service. The backslash
/// is the default escape character in PostgreSQL's `LIKE`, so it is escaped too.
pub fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

/// The outcome of one idempotent commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitOutcome<T> {
    /// First observation of the idempotency key; the effect was written.
    Applied(T),
    /// An identical effect already exists; nothing new was written.
    Replayed(T),
}

impl<T> CommitOutcome<T> {
    /// The committed value, whichever way the commit resolved.
    pub fn into_inner(self) -> T {
        match self {
            Self::Applied(value) | Self::Replayed(value) => value,
        }
    }

    /// Whether this was the first write rather than a replay.
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    /// Whether an identical effect already existed.
    pub fn is_replayed(&self) -> bool {
        matches!(self, Self::Replayed(_))
    }

    /// Borrow the committed value without consuming the outcome.
    pub fn value(&self) -> &T {
        match self {
            Self::Applied(value) | Self::Replayed(value) => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_metacharacters_are_escaped() {
        // The whole point: a caller-supplied wildcard must not widen the search.
        assert_eq!(escape_like("plain"), "plain");
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("back\\slash"), "back\\\\slash");
        assert_eq!(escape_like("%_\\"), "\\%\\_\\\\");
    }

    #[test]
    fn escaping_leaves_ordinary_text_untouched() {
        // A search that escapes everything would be unreadable and no faster.
        let ordinary = "grgs-25-001 abc 123";
        assert_eq!(escape_like(ordinary), ordinary);
    }

    #[test]
    fn escaping_is_length_preserving_for_ordinary_input() {
        let ordinary = "GRGS-25-001";
        assert_eq!(escape_like(ordinary).len(), ordinary.len());
    }

    #[test]
    fn commit_outcome_distinguishes_applied_from_replayed() {
        let applied: CommitOutcome<u32> = CommitOutcome::Applied(7);
        let replayed: CommitOutcome<u32> = CommitOutcome::Replayed(7);
        assert!(applied.is_applied());
        assert!(!applied.is_replayed());
        assert!(replayed.is_replayed());
        assert!(!replayed.is_applied());
    }

    #[test]
    fn commit_outcome_equality_covers_the_variant() {
        // Two outcomes carrying the same value are not the same outcome: the
        // variant is what a caller branches on.
        assert_ne!(CommitOutcome::Applied(7), CommitOutcome::Replayed(7));
        assert_eq!(CommitOutcome::Applied(7), CommitOutcome::Applied(7));
        assert_eq!(CommitOutcome::Replayed("x"), CommitOutcome::Replayed("x"));
    }

    #[test]
    fn commit_outcome_exposes_the_value_every_way() {
        let applied: CommitOutcome<String> = CommitOutcome::Applied("row".to_owned());
        assert_eq!(applied.value(), "row");
        assert_eq!(applied.clone().into_inner(), "row");

        let replayed: CommitOutcome<String> = CommitOutcome::Replayed("row".to_owned());
        assert_eq!(replayed.into_inner(), "row");
    }
}
