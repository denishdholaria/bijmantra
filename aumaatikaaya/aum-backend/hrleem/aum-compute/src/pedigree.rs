//! Pedigree relationship (A-matrix) kernel.

#![allow(missing_docs)]
//!
//! ## Purpose
//! Numerator relationship matrix from sire/dam pedigree records (Henderson's
//! tabular method): diagonal `1 + F` with inbreeding, off-diagonals from
//! coancestry. Feeds BLUP solvers that accept a pedigree `A` in place of a
//! genomic `G`.
//!
//! ## Input contract
//! - `sire_ids[i]` / `dam_ids[i]` are zero-based row indices into the same
//!   ordering, or any negative value for an unknown parent.
//! - Parents must be listed before their offspring (topological order); a
//!   non-negative id that does not satisfy this, or that points outside the
//!   population, is rejected — it can only come from a corrupt pedigree.
//! - Both slices must be non-empty and equally long.
//!
//! ## Correction vs the prototype
//! The `rust/` prototype (`rust/src/matrix.rs`, now git history) filled each
//! row's upper triangle from the *elder* individual's parents, whose columns
//! for younger individuals are still empty at that point — so every
//! parent-offspring relationship computed as `0.0` and the result was
//! near-identity. This module instead completes each row from the *younger*
//! individual's parents, whose rows are already complete by topological
//! order. The inbreeding diagonal is unchanged.
//!
//! ## Non-responsibilities
//! Genomic relationships (see `kinship`), persistence, and tenancy.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};

/// Full relationship matrix, row-major `n` by `n`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PedigreeMatrix {
    pub matrix: Vec<f64>,
    pub n: usize,
}

/// Direct inverse with per-animal inbreeding from a completed A-matrix:
/// `inbreeding[i]` is F for the animal at row i (A[i,i] - 1).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PedigreeInverse {
    /// Row-major `n` by `n` inverse, exact dyadic rationals for ordinary
    /// pedigrees (halves and quarters accumulate without rounding).
    pub inverse: Vec<f64>,
    /// Inbreeding coefficient per animal, in row order.
    pub inbreeding: Vec<f64>,
    pub n: usize,
}

/// Tabular A-matrix. See the module docs for the ordering contract and the
/// correction applied relative to the prototype.
pub fn a_matrix(sire_ids: &[i32], dam_ids: &[i32]) -> Result<PedigreeMatrix> {
    if sire_ids.is_empty() {
        return Err("pedigree must not be empty");
    }
    if sire_ids.len() != dam_ids.len() {
        return Err("sire and dam slices must have equal length");
    }
    let n = sire_ids.len();

    /// Resolve one parent id: `None` for unknown, index for known.
    /// Known parents must precede the offspring and lie inside the
    /// population; anything else is a corrupt pedigree, not a skip.
    fn parent(id: i32, offspring: usize, n: usize) -> Result<Option<usize>> {
        if id < 0 {
            return Ok(None);
        }
        let p = id as usize;
        if p >= n || p >= offspring {
            return Err("parent must precede offspring and lie inside the pedigree");
        }
        Ok(Some(p))
    }

    let mut a = vec![0.0; n * n];
    for j in 0..n {
        let sire = parent(sire_ids[j], j, n)?;
        let dam = parent(dam_ids[j], j, n)?;
        // Off-diagonal from the younger side: both parent rows are complete
        // for every column `k < j` by topological order.
        for k in 0..j {
            let mut rel = 0.0;
            if let Some(s) = sire {
                rel += 0.5 * a[s * n + k];
            }
            if let Some(d) = dam {
                rel += 0.5 * a[d * n + k];
            }
            a[j * n + k] = rel;
            a[k * n + j] = rel;
        }
        // Inbreeding diagonal: 1 + coancestry of the parents.
        a[j * n + j] = match (sire, dam) {
            (Some(s), Some(d)) => 1.0 + 0.5 * a[s * n + d],
            _ => 1.0,
        };
    }
    Ok(PedigreeMatrix { matrix: a, n })
}

/// Direct inverse of the numerator relationship matrix (Henderson 1976):
/// from the TDT' decomposition, A^-1 is the sum over animals of
/// (1/d_ii) * v_i * v_i' with v_i = e_i - e_sire/2 - e_dam/2 over known
/// parents. No numerical inversion, no ridge, no epsilon: the only
/// divisions are by the Mendelian sampling variances d_ii, which are
/// strictly positive for any pedigree whose inbreeding has not saturated
/// (d_ii <= 0 fails explicitly rather than dividing by zero).
///
/// Mendelian sampling variances, matching the tabular diagonal rule
/// above (F from the completed A, unknown parents contribute nothing):
/// - both parents known: d = 0.5 - (F_sire + F_dam) / 4
/// - one parent known:   d = 0.75 - F_known / 4
/// - no parents known:   d = 1.0
///
/// Selfing (sire == dam) falls out of the same outer product with the
/// parent entered twice. Unknown parents are base founders by the same
/// convention as `a_matrix`: the model does not distinguish an unknown
/// parent from a known unrelated founder, and claims no such
/// distinction.
pub fn a_inverse(sire_ids: &[i32], dam_ids: &[i32]) -> Result<PedigreeInverse> {
    let full = a_matrix(sire_ids, dam_ids)?;
    let n = full.n;
    let at = |i: usize, j: usize| full.matrix[i * n + j];

    let mut inverse = vec![0.0; n * n];
    let mut inbreeding = vec![0.0; n];
    for i in 0..n {
        inbreeding[i] = at(i, i) - 1.0;
        let sire = if sire_ids[i] < 0 {
            None
        } else {
            Some(sire_ids[i] as usize)
        };
        let dam = if dam_ids[i] < 0 {
            None
        } else {
            Some(dam_ids[i] as usize)
        };
        // a_matrix already validated topology; indices are safe here.
        let d = match (sire, dam) {
            (Some(s), Some(dm)) => 0.5 - (at(s, s) - 1.0 + at(dm, dm) - 1.0) / 4.0,
            (Some(s), None) | (None, Some(s)) => 0.75 - (at(s, s) - 1.0) / 4.0,
            (None, None) => 1.0,
        };
        if !d.is_finite() || d <= 0.0 {
            return Err(
                "inbreeding saturates Mendelian sampling variance; no inverse representable",
            );
        }
        // Rank-one update (1/d) * v * v' with v = e_i - e_s/2 - e_d/2.
        // A selfing parent enters twice, giving v_sire = -1 lanes
        // automatically through the two identical subtractions below.
        let mut touched = [i; 3];
        let mut weights = [1.0, 0.0, 0.0];
        let mut lanes = 1;
        for parent in [sire, dam].into_iter().flatten() {
            touched[lanes] = parent;
            weights[lanes] = -0.5;
            lanes += 1;
        }
        // Merge lanes that name the same animal (selfing): weights add.
        let mut k = 0;
        while k < lanes {
            let mut m = k + 1;
            while m < lanes {
                if touched[m] == touched[k] {
                    weights[k] += weights[m];
                    lanes -= 1;
                    touched[m] = touched[lanes];
                    weights[m] = weights[lanes];
                } else {
                    m += 1;
                }
            }
            k += 1;
        }
        for a in 0..lanes {
            for b in 0..lanes {
                inverse[touched[a] * n + touched[b]] += weights[a] * weights[b] / d;
            }
        }
    }
    Ok(PedigreeInverse {
        inverse,
        inbreeding,
        n,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_offspring_trio_is_half() {
        // Founders 0, 1; offspring 2 = 0 x 1.
        let m = a_matrix(&[-1, -1, 0], &[-1, -1, 1]).unwrap();
        let at = |i: usize, j: usize| m.matrix[i * 3 + j];
        assert_eq!(at(0, 0), 1.0);
        assert_eq!(at(1, 1), 1.0);
        assert_eq!(at(2, 2), 1.0);
        // The prototype returned 0.0 here; the corrected loop returns 0.5.
        assert_eq!(at(0, 2), 0.5);
        assert_eq!(at(2, 0), 0.5);
        assert_eq!(at(1, 2), 0.5);
        assert_eq!(at(2, 1), 0.5);
        assert_eq!(at(0, 1), 0.0);
    }

    #[test]
    fn selfing_gives_inbreeding_diagonal() {
        // Offspring 1 = 0 x 0: A[1][0] = 1.0, A[1][1] = 1.5.
        let m = a_matrix(&[-1, 0], &[-1, 0]).unwrap();
        let at = |i: usize, j: usize| m.matrix[i * 2 + j];
        assert_eq!(at(1, 0), 1.0);
        assert_eq!(at(0, 1), 1.0);
        assert_eq!(at(1, 1), 1.5);
    }

    #[test]
    fn corrupt_pedigree_is_rejected() {
        // Parent listed after offspring.
        assert!(a_matrix(&[1, -1], &[-1, -1]).is_err());
        // Dangling parent reference.
        assert!(a_matrix(&[7, -1], &[-1, -1]).is_err());
        // Mismatched and empty inputs.
        assert!(a_matrix(&[-1], &[-1, -1]).is_err());
        assert!(a_matrix(&[], &[]).is_err());
    }

    #[test]
    fn founders_only_is_identity() {
        let m = a_matrix(&[-1, -1, -1], &[-1, -1, -1]).unwrap();
        for i in 0..3 {
            for j in 0..3 {
                assert_eq!(m.matrix[i * 3 + j], if i == j { 1.0 } else { 0.0 });
            }
        }
    }

    /// Multiply A by the direct inverse; must approximate identity.
    fn assert_inverse_consistent(sire: &[i32], dam: &[i32]) {
        let n = sire.len();
        let a = a_matrix(sire, dam).unwrap();
        let inv = a_inverse(sire, dam).unwrap();
        assert_eq!(inv.n, n);
        assert_eq!(inv.inverse.len(), n * n);
        for i in 0..n {
            for j in 0..n {
                let mut sum = 0.0;
                for k in 0..n {
                    sum += a.matrix[i * n + k] * inv.inverse[k * n + j];
                }
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    (sum - expected).abs() < 1e-9,
                    "A * A^-1 [{i},{j}] = {sum}, want {expected}"
                );
            }
        }
        // Inbreeding matches the A diagonal by definition.
        for i in 0..n {
            assert!((inv.inbreeding[i] - (a.matrix[i * n + i] - 1.0)).abs() < 1e-12);
            assert!(inv.inbreeding[i] >= 0.0);
        }
    }

    #[test]
    fn inverse_trio_matches_hand_computation() {
        // Founders 0, 1; offspring 2 = 0 x 1. Henderson's rules with
        // d = [1, 1, 0.5] give A^-1 row by row:
        // [[1.5, 0.5, -1], [0.5, 1.5, -1], [-1, -1, 2]] (verified by hand
        // against A x A^-1 = I before encoding).
        let inv = a_inverse(&[-1, -1, 0], &[-1, -1, 1]).unwrap();
        let at = |i: usize, j: usize| inv.inverse[i * 3 + j];
        assert_eq!(at(0, 0), 1.5);
        assert_eq!(at(1, 1), 1.5);
        assert_eq!(at(2, 2), 2.0);
        assert_eq!(at(0, 1), 0.5);
        assert_eq!(at(1, 0), 0.5);
        assert_eq!(at(0, 2), -1.0);
        assert_eq!(at(2, 0), -1.0);
        assert_eq!(at(1, 2), -1.0);
        assert_eq!(at(2, 1), -1.0);
        assert_eq!(inv.inbreeding, vec![0.0, 0.0, 0.0]);
        assert_inverse_consistent(&[-1, -1, 0], &[-1, -1, 1]);
    }

    #[test]
    fn inverse_selfing_matches_hand_computation() {
        // Offspring 1 = 0 x 0. d_11 = 0.5 gives A^-1 =
        // [[3, -2], [-2, 2]] (verified by hand against A x A^-1 = I).
        let inv = a_inverse(&[-1, 0], &[-1, 0]).unwrap();
        let at = |i: usize, j: usize| inv.inverse[i * 2 + j];
        assert_eq!(at(0, 0), 3.0);
        assert_eq!(at(1, 1), 2.0);
        assert_eq!(at(0, 1), -2.0);
        assert_eq!(at(1, 0), -2.0);
        assert_eq!(inv.inbreeding[1], 0.5);
        assert_inverse_consistent(&[-1, 0], &[-1, 0]);
    }

    #[test]
    fn inverse_full_sib_pair() {
        // Full sibs 2, 3 = 0 x 1 share coancestry 0.25 through parents.
        let sire = [-1, -1, 0, 0];
        let dam = [-1, -1, 1, 1];
        let a = a_matrix(&sire, &dam).unwrap();
        let at = |i: usize, j: usize| a.matrix[i * 4 + j];
        assert_eq!(at(2, 3), 0.5);
        assert_eq!(at(3, 2), 0.5);
        assert_eq!(at(2, 2), 1.0);
        assert_inverse_consistent(&sire, &dam);
    }

    #[test]
    fn inverse_grandparent_chain_propagates() {
        // Order [G, U, P, V, C]: P(2) = G x U, C(4) = P x V.
        // Relatedness halves each generation: 0.5, then 0.25.
        let sire = [-1, -1, 0, -1, 2];
        let dam = [-1, -1, 1, -1, 3];
        let a = a_matrix(&sire, &dam).unwrap();
        let at = |i: usize, j: usize| a.matrix[i * 5 + j];
        assert_eq!(at(2, 0), 0.5);
        assert_eq!(at(4, 2), 0.5);
        assert_eq!(at(4, 0), 0.25);
        // U is P's dam, hence C's grand-dam: the halving rule holds there too.
        assert_eq!(at(4, 1), 0.25);
        assert_inverse_consistent(&sire, &dam);
    }

    #[test]
    fn inverse_full_sib_mating_is_inbred() {
        // Full-sib mating S1(2) x S2(3) (both 0 x 1) -> C(4):
        // textbook F_C = 0.25, so A[C,C] = 1.25.
        let sire = [-1, -1, 0, 0, 2];
        let dam = [-1, -1, 1, 1, 3];
        let a = a_matrix(&sire, &dam).unwrap();
        let at = |i: usize, j: usize| a.matrix[i * 5 + j];
        assert_eq!(at(4, 4), 1.25);
        assert_eq!(at(4, 2), 0.75);
        assert_eq!(at(4, 0), 0.5);
        assert_inverse_consistent(&sire, &dam);
        let inv = a_inverse(&sire, &dam).unwrap();
        assert_eq!(inv.inbreeding[4], 0.25);
    }

    #[test]
    fn inverse_unknown_parent_is_founder() {
        // Offspring 1 = 0 x unknown: no inbreeding possible, half
        // relationship to the known sire only.
        let inv = a_inverse(&[-1, 0], &[-1, -1]).unwrap();
        let at = |i: usize, j: usize| inv.inverse[i * 2 + j];
        // d_11 = 0.75: (1,1) += 4/3, (1,0) -= 2/3, (0,0) += 1 + 1/3.
        assert_eq!(at(1, 0), -2.0 / 3.0);
        assert_eq!(at(1, 1), 4.0 / 3.0);
        assert_eq!(at(0, 0), 4.0 / 3.0);
        assert_eq!(inv.inbreeding, vec![0.0, 0.0]);
        assert_inverse_consistent(&[-1, 0], &[-1, -1]);
    }

    #[test]
    fn inverse_rejects_corrupt_pedigree() {
        // Cycle A -> B -> A cannot be topologically ordered: whichever
        // order is submitted, some parent follows its offspring.
        assert!(a_inverse(&[1, 0], &[1, 0]).is_err());
        assert!(a_inverse(&[1, -1], &[-1, -1]).is_err());
        assert!(a_inverse(&[], &[]).is_err());
    }
}
