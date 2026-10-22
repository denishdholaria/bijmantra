//! Pedigree lineage resolution over owned domain facts.
//!
//! ## Purpose
//! Answer one question from breeding-owned records: for each supplied
//! analysis individual, which actual cross produced it and who were the
//! parents? The answer is parentage triples in canonical topological
//! order — the scientific input the compute cell's
//! `pedigree-relationship` method consumes. No mathematics lives here:
//! no relationship coefficients, no A-matrix, no inversion. Those belong
//! to the compute cell; this module owns domain facts and their
//! deterministic ordering.
//!
//! ## Input contract
//! - Individuals arrive as cell-issued public ids (UUIDv7), 1 to
//!   [`MAX_LINEAGE_INDIVIDUALS`]. The caller maps its own lookup keys
//!   (e.g. accession numbers) to public ids before calling; names never
//!   enter this contract.
//! - Only actual crosses (`breeding_cross`) justify parentage. A progeny
//!   row must name one; planned crosses cannot satisfy the reference by
//!   construction (separate table).
//!
//! ## Semantics (preserved from the proven Python lineage)
//! - Sexed-role mapping, stated once: sire = the cross's `male_parent`,
//!   dam = the cross's `female_parent`. The legacy positional
//!   (parent1, parent2) vocabulary is not reproduced.
//! - An individual with no progeny row is an unknown founder
//!   (`sire = dam = None`), never a failure. Cross-tenant rows are
//!   invisible by tenant scoping + RLS, so they resolve as founders by
//!   the same rule — no cross-tenant record is ever read.
//! - A progeny row whose cross cannot be read in-tenant is an explicit
//!   failure: visible parentage evidence with unreadable backing is a
//!   lineage defect, never a silent founder. Unknown biological
//!   parentage and missing backing records are not the same thing.
//! - Ancestor closure: every referenced parent that itself has a visible
//!   progeny row is resolved recursively through its own producing
//!   actual cross, until founder endpoints. Only ancestors reachable
//!   through authoritative records are ever added — nothing is invented,
//!   inferred, or parsed.
//! - Self-reference (`offspring == sire` or `offspring == dam`) is fatal.
//!   Legitimate selfing (`sire == dam`, both different from the
//!   offspring) is accepted: one parent entry, one lineage edge set.
//! - Fatal, explicit, never repaired: empty request, duplicate request
//!   individuals, self-reference, parent cycle, dangling cross
//!   reference, budget exhaustion.
//!
//! ## Canonical ordering
//! Kahn ordering with a ready set sorted by public-id bytes (an explicit
//! total order, documented here — not SQL row order, not hash-map
//! iteration, not insertion order). Parents precede offspring. The same
//! lineage resolves identically across row-order changes, insertion
//! orders, repeated reads, and process restarts, so the downstream
//! scientific intent stays deterministic.
//!
//! ## Non-responsibilities
//! Persistence and tenancy enforcement (the store + RLS), HTTP, and any
//! numerical science.

use std::collections::{BTreeMap, BTreeSet};

use bij_kernel::Denial;

use crate::types::PublicId;

/// Maximum analysis individuals per lineage resolution. Mirrors the
/// compute cell's pedigree population cap so resolved lineage always
/// fits the downstream `pedigree-relationship` job.
pub const MAX_LINEAGE_INDIVIDUALS: usize = 200;

/// Maximum total individuals in the expanded ancestor closure,
/// including the requested set. Same value as the request cap, and for
/// the same reason: the downstream compute pedigree/REML/BLUP population
/// cap is 200, so a larger closure could not be consumed. Exhaustion is
/// an explicit failure, never silent truncation.
pub const MAX_EXPANDED_INDIVIDUALS: usize = 200;

/// Maximum ancestor generations expanded from the analysis set. A
/// resource guard bounding recursion work and store reads, not a science
/// filter: recorded pedigrees rarely exceed a dozen generations, and the
/// total-individual cap remains the binding constraint. Exhaustion is an
/// explicit failure.
pub const MAX_EXPANSION_DEPTH: u32 = 32;

/// Resolution status. `NoPedigree` is a valid scientific state (explicit
/// unrelated-founder policy downstream), not a failure. It is distinct
/// from `InvalidInput` (malformed lineage) and from authorization
/// denials (which never reach this value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineageStatus {
    Available,
    NoPedigree,
}

impl LineageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "AVAILABLE",
            Self::NoPedigree => "NO_PEDIGREE_AVAILABLE",
        }
    }
}

/// One resolved triple: the individual, its sire and dam (each `None`
/// for unknown/base founder), and the producing actual cross (`None`
/// exactly when both parents are unknown). Parallel to the compute
/// cell's pedigree input shape, with public ids instead of names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageTriple {
    pub individual: PublicId,
    pub sire: Option<PublicId>,
    pub dam: Option<PublicId>,
    pub cross_ref: Option<PublicId>,
}

/// A resolved lineage in canonical topological order: parents precede
/// offspring across the full ancestor closure. `observed` marks, per
/// position, whether the individual belongs to the requested analysis
/// set (`true`) or was added by ancestor expansion (`false`, ancestor
/// only — no observations are ever fabricated for these positions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageResolution {
    pub status: LineageStatus,
    pub triples: Vec<LineageTriple>,
    pub observed: Vec<bool>,
}

/// Validate the requested individual set: non-empty, bounded, unique.
/// Shape failures are `InvalidInput` before any store read.
pub fn validate_request(individuals: &[PublicId]) -> Result<(), Denial> {
    if individuals.is_empty() || individuals.len() > MAX_LINEAGE_INDIVIDUALS {
        return Err(Denial::InvalidInput);
    }
    let mut seen = BTreeSet::new();
    for id in individuals {
        if !seen.insert(id.as_uuid()) {
            return Err(Denial::InvalidInput);
        }
    }
    Ok(())
}

/// Order resolved triples canonically: parents before offspring (Kahn
/// over in-set parent links), ties broken by public-id byte order.
/// Links to parents outside the set need no ordering (restricted
/// population: never expanded). A parent cycle is `InvalidInput`.
/// Self-parents are rejected here as well, so callers have one choke
/// point — though the cell also rejects them before calling.
pub fn canonical_order(mut triples: Vec<LineageTriple>) -> Result<Vec<LineageTriple>, Denial> {
    for triple in &triples {
        if triple.sire == Some(triple.individual) || triple.dam == Some(triple.individual) {
            return Err(Denial::InvalidInput);
        }
    }
    let in_set: BTreeSet<uuid::Uuid> = triples
        .iter()
        .map(|triple| triple.individual.as_uuid())
        .collect();
    // Pending counts count in-set parents only; children adjacency likewise.
    let mut pending: BTreeMap<uuid::Uuid, usize> = BTreeMap::new();
    let mut children: BTreeMap<uuid::Uuid, Vec<uuid::Uuid>> = BTreeMap::new();
    for triple in &triples {
        let id = triple.individual.as_uuid();
        let mut count = 0;
        for parent in [triple.sire, triple.dam].into_iter().flatten() {
            let uuid = parent.as_uuid();
            if in_set.contains(&uuid) {
                count += 1;
                children.entry(uuid).or_default().push(id);
            }
        }
        pending.insert(id, count);
    }
    // BTreeSet iteration is byte order on the UUID: the documented
    // deterministic tie-break, independent of input order.
    let mut ready: BTreeSet<uuid::Uuid> = pending
        .iter()
        .filter_map(|(id, count)| (*count == 0).then_some(*id))
        .collect();
    let mut order: Vec<uuid::Uuid> = Vec::with_capacity(triples.len());
    while let Some(next) = ready.iter().next().copied() {
        ready.remove(&next);
        order.push(next);
        if let Some(kids) = children.get(&next) {
            for kid in kids {
                if let Some(count) = pending.get_mut(kid) {
                    *count -= 1;
                    if *count == 0 {
                        ready.insert(*kid);
                    }
                }
            }
        }
    }
    if order.len() != triples.len() {
        return Err(Denial::InvalidInput);
    }
    let position: BTreeMap<uuid::Uuid, usize> = order
        .iter()
        .enumerate()
        .map(|(pos, id)| (*id, pos))
        .collect();
    triples.sort_by_key(|triple| position[&triple.individual.as_uuid()]);
    Ok(triples)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> PublicId {
        PublicId::new_uuid7()
    }

    fn triple(
        individual: PublicId,
        sire: Option<PublicId>,
        dam: Option<PublicId>,
    ) -> LineageTriple {
        LineageTriple {
            individual,
            sire,
            dam,
            cross_ref: None,
        }
    }

    #[test]
    fn request_validation_bounds_and_uniqueness() {
        assert!(validate_request(&[]).is_err());
        assert!(validate_request(&[id()]).is_ok());
        let dup = id();
        assert!(validate_request(&[dup, dup]).is_err());
        let big = (0..=MAX_LINEAGE_INDIVIDUALS)
            .map(|_| id())
            .collect::<Vec<_>>();
        assert!(validate_request(&big).is_err());
        let max = (0..MAX_LINEAGE_INDIVIDUALS)
            .map(|_| id())
            .collect::<Vec<_>>();
        assert!(validate_request(&max).is_ok());
    }

    #[test]
    fn founders_keep_input_independent_byte_order() {
        // No parentage: order is pure public-id byte order regardless of
        // the request order (row-order independence pinned by reversal).
        let (a, b, c) = (id(), id(), id());
        let forward = canonical_order(vec![
            triple(a, None, None),
            triple(b, None, None),
            triple(c, None, None),
        ])
        .unwrap();
        let backward = canonical_order(vec![
            triple(c, None, None),
            triple(b, None, None),
            triple(a, None, None),
        ])
        .unwrap();
        assert_eq!(forward, backward);
        let mut sorted = [a, b, c];
        sorted.sort_by_key(|id| id.as_uuid());
        assert_eq!(
            forward
                .iter()
                .map(|triple| triple.individual)
                .collect::<Vec<_>>(),
            sorted
        );
    }

    #[test]
    fn parents_precede_offspring_despite_input_order() {
        let (f1, f2, kid) = (id(), id(), id());
        let triples = vec![
            triple(kid, Some(f1), Some(f2)),
            triple(f2, None, None),
            triple(f1, None, None),
        ];
        let ordered = canonical_order(triples).unwrap();
        let pos = |wanted: PublicId| {
            ordered
                .iter()
                .position(|triple| triple.individual == wanted)
                .unwrap()
        };
        assert!(pos(f1) < pos(kid) && pos(f2) < pos(kid));
    }

    #[test]
    fn external_parents_need_no_expansion() {
        // Parents outside the set are opaque endpoints: no recursion, no
        // failure, offspring still ordered after in-set members.
        let (ext, founder, kid) = (id(), id(), id());
        let ordered = canonical_order(vec![
            triple(kid, Some(ext), Some(founder)),
            triple(founder, None, None),
        ])
        .unwrap();
        assert_eq!(ordered.len(), 2);
        assert_eq!(ordered[1].individual, kid);
        assert_eq!(ordered[1].sire, Some(ext));
    }

    #[test]
    fn self_parent_and_cycle_are_fatal() {
        let ego = id();
        assert!(canonical_order(vec![triple(ego, Some(ego), None)]).is_err());
        let (x, y) = (id(), id());
        // A -> B -> A in either submission order: some parent always
        // follows its offspring, so Kahn cannot complete.
        assert!(
            canonical_order(vec![triple(x, Some(y), None), triple(y, Some(x), None),]).is_err()
        );
    }
}
