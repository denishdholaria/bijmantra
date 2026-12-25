//! Pairwise sequence-alignment kernels.

#![allow(missing_docs)]
//!
//! ## Purpose
//! Exact dynamic-programming alignment for short sequences: global
//! (Needleman-Wunsch), local (Smith-Waterman), and a wildcard motif scanner.
//! Intended for marker flanks, primers, and short haplotype windows — not
//! for whole-genome alignment.
//!
//! ## Contracts and budgets
//! - Scoring is integer (`match_score`, `mismatch_score`, `gap_penalty`);
//!   traceback prefers diagonal, then up, then left, so ties resolve
//!   deterministically.
//! - The score matrix holds `(n + 1) * (m + 1)` `i32` cells over Unicode
//!   scalar counts. Inputs whose product overflows, or exceeds
//!   [`MAX_ALIGNMENT_CELLS`], are rejected: the budget is a contract bound,
//!   and `i as i32 * gap_penalty` initialization would overflow past it.
//! - `search_motif` matches `.` and `N` as single-character wildcards with
//!   char-consistent indexing; an empty motif matches nothing.
//!
//! ## Provenance
//! Adapted from the `rust/` browser prototype (`rust/src/sequence.rs`, now
//! git history): `JsValue` shells removed, the byte/char index mixing in the
//! motif scanner repaired (matching and slicing now both run on chars), and
//! dimension/overflow guards added. Scoring and traceback are unchanged.
//!
//! ## Non-responsibilities
//! Regex motifs, affine gaps, multiple alignment, persistence, and tenancy.

use crate::pca_svd::Result;
use serde::{Deserialize, Serialize};

/// Documented resource budget for one alignment score matrix, in cells.
pub const MAX_ALIGNMENT_CELLS: usize = 4_000_000;

fn check_seqs(s1: &[char], s2: &[char]) -> Result<(usize, usize)> {
    let (n, m) = (s1.len(), s2.len());
    let cells = (n + 1)
        .checked_mul(m + 1)
        .ok_or("alignment dimensions overflow")?;
    if cells > MAX_ALIGNMENT_CELLS {
        return Err("alignment exceeds the cell budget");
    }
    Ok((n, m))
}

/// One pairwise alignment: optimal score plus gapped traceback strings.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Alignment {
    pub score: i32,
    pub aligned_a: String,
    pub aligned_b: String,
}

/// Global alignment (Needleman-Wunsch).
pub fn needleman_wunsch(
    seq_a: &str,
    seq_b: &str,
    match_score: i32,
    mismatch_score: i32,
    gap_penalty: i32,
) -> Result<Alignment> {
    let s1: Vec<char> = seq_a.chars().collect();
    let s2: Vec<char> = seq_b.chars().collect();
    let (n, m) = check_seqs(&s1, &s2)?;
    let stride = m + 1;
    let mut score = vec![0i32; (n + 1) * stride];
    for i in 0..=n {
        score[i * stride] = (i as i64 * gap_penalty as i64)
            .try_into()
            .map_err(|_| "alignment score overflow")?;
    }
    for (j, slot) in score.iter_mut().enumerate().take(m + 1) {
        *slot = (j as i64 * gap_penalty as i64)
            .try_into()
            .map_err(|_| "alignment score overflow")?;
    }
    for i in 1..=n {
        for j in 1..=m {
            let step = if s1[i - 1] == s2[j - 1] {
                match_score
            } else {
                mismatch_score
            };
            let diag = score[(i - 1) * stride + (j - 1)].saturating_add(step);
            let up = score[(i - 1) * stride + j].saturating_add(gap_penalty);
            let left = score[i * stride + (j - 1)].saturating_add(gap_penalty);
            score[i * stride + j] = diag.max(up).max(left);
        }
    }
    let mut a = String::new();
    let mut b = String::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 {
            let step = if s1[i - 1] == s2[j - 1] {
                match_score
            } else {
                mismatch_score
            };
            if score[i * stride + j] == score[(i - 1) * stride + (j - 1)].saturating_add(step) {
                a.push(s1[i - 1]);
                b.push(s2[j - 1]);
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && score[i * stride + j] == score[(i - 1) * stride + j].saturating_add(gap_penalty)
        {
            a.push(s1[i - 1]);
            b.push('-');
            i -= 1;
        } else {
            a.push('-');
            b.push(s2[j - 1]);
            j -= 1;
        }
    }
    Ok(Alignment {
        score: score[n * stride + m],
        aligned_a: a.chars().rev().collect(),
        aligned_b: b.chars().rev().collect(),
    })
}

/// Local alignment (Smith-Waterman): best-scoring local segment, score
/// never negative.
pub fn smith_waterman(
    seq_a: &str,
    seq_b: &str,
    match_score: i32,
    mismatch_score: i32,
    gap_penalty: i32,
) -> Result<Alignment> {
    let s1: Vec<char> = seq_a.chars().collect();
    let s2: Vec<char> = seq_b.chars().collect();
    let (n, m) = check_seqs(&s1, &s2)?;
    let stride = m + 1;
    let mut score = vec![0i32; (n + 1) * stride];
    let (mut best, mut best_i, mut best_j) = (0i32, 0usize, 0usize);
    for i in 1..=n {
        for j in 1..=m {
            let step = if s1[i - 1] == s2[j - 1] {
                match_score
            } else {
                mismatch_score
            };
            let diag = score[(i - 1) * stride + (j - 1)].saturating_add(step);
            let up = score[(i - 1) * stride + j].saturating_add(gap_penalty);
            let left = score[i * stride + (j - 1)].saturating_add(gap_penalty);
            let cell = diag.max(up).max(left).max(0);
            score[i * stride + j] = cell;
            if cell > best {
                best = cell;
                best_i = i;
                best_j = j;
            }
        }
    }
    let mut a = String::new();
    let mut b = String::new();
    let (mut i, mut j) = (best_i, best_j);
    while i > 0 && j > 0 && score[i * stride + j] > 0 {
        let step = if s1[i - 1] == s2[j - 1] {
            match_score
        } else {
            mismatch_score
        };
        if score[i * stride + j] == score[(i - 1) * stride + (j - 1)].saturating_add(step) {
            a.push(s1[i - 1]);
            b.push(s2[j - 1]);
            i -= 1;
            j -= 1;
        } else if score[i * stride + j] == score[(i - 1) * stride + j].saturating_add(gap_penalty) {
            a.push(s1[i - 1]);
            b.push('-');
            i -= 1;
        } else {
            a.push('-');
            b.push(s2[j - 1]);
            j -= 1;
        }
    }
    Ok(Alignment {
        score: best,
        aligned_a: a.chars().rev().collect(),
        aligned_b: b.chars().rev().collect(),
    })
}

/// One motif hit: char offsets into the genome.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MotifHit {
    pub start: usize,
    pub end: usize,
    pub matched: String,
}

/// Exact motif scan where `.` and `N` match any single character.
///
/// Offsets count Unicode scalars, consistently with matching. An empty
/// motif returns no hits.
pub fn search_motif(genome: &str, motif: &str) -> Result<Vec<MotifHit>> {
    let genome_chars: Vec<char> = genome.chars().collect();
    let motif_chars: Vec<char> = motif.chars().collect();
    if motif_chars.is_empty() {
        return Ok(Vec::new());
    }
    if motif_chars.len() > genome_chars.len() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for i in 0..=(genome_chars.len() - motif_chars.len()) {
        let mut matched = true;
        for (k, &mc) in motif_chars.iter().enumerate() {
            let gc = genome_chars[i + k];
            if mc != '.' && mc != 'N' && mc != gc {
                matched = false;
                break;
            }
        }
        if matched {
            hits.push(MotifHit {
                start: i,
                end: i + motif_chars.len(),
                matched: genome_chars[i..i + motif_chars.len()].iter().collect(),
            });
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nw_identical_sequences_score_full_and_align_clean() {
        let r = needleman_wunsch("ACGT", "ACGT", 2, -1, -2).unwrap();
        assert_eq!(r.score, 8);
        assert_eq!(r.aligned_a, "ACGT");
        assert_eq!(r.aligned_b, "ACGT");
    }

    #[test]
    fn nw_alignments_have_equal_length_over_valid_alphabet() {
        let r = needleman_wunsch("ACGT", "AGT", 2, -1, -2).unwrap();
        assert_eq!(r.aligned_a.chars().count(), r.aligned_b.chars().count());
        for (a, b) in r.aligned_a.chars().zip(r.aligned_b.chars()) {
            assert!(a == '-' || "ACGT".contains(a));
            assert!(b == '-' || "ACGT".contains(b));
        }
        // One deletion of cost -2: 3 matches * 2 - 2 = 4.
        assert_eq!(r.score, 4);
    }

    #[test]
    fn sw_score_nonnegative_and_bounded_by_nw() {
        // Identical sequences: local == global == full match.
        let sw = smith_waterman("ACGT", "ACGT", 2, -1, -2).unwrap();
        let nw = needleman_wunsch("ACGT", "ACGT", 2, -1, -2).unwrap();
        assert_eq!((sw.score, nw.score), (8, 8));
        // All-mismatch: global goes negative, local floors at zero.
        let sw0 = smith_waterman("AAAA", "TTTT", 2, -1, -2).unwrap();
        let nw0 = needleman_wunsch("AAAA", "TTTT", 2, -1, -2).unwrap();
        assert_eq!((sw0.score, nw0.score), (0, -4));
        assert!(sw.score <= nw.score.max(0));
        assert!(sw0.score <= nw0.score.max(0));
    }

    #[test]
    fn motif_hits_carry_bounds_and_matched_text() {
        let hits = search_motif("ACGTACGT", "CGT").unwrap();
        assert_eq!(hits.len(), 2);
        for h in &hits {
            assert_eq!(h.end - h.start, 3);
            assert_eq!(h.matched.chars().count(), 3);
            assert_eq!(h.matched, "CGT");
        }
        assert_eq!(hits[0].start, 1);
        assert_eq!(hits[1].start, 5);
        // Wildcards match anything; empty motif matches nothing.
        assert_eq!(search_motif("ACGT", "N.N").unwrap().len(), 2);
        assert!(search_motif("ACGT", "").unwrap().is_empty());
    }
}
