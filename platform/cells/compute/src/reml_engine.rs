//! Two-component REML for V = var_a * Z*A*Z' + var_e * I.
//!
//! Corrections relative to the Fortran source:
//! - Uses the actual average-information matrix.
//! - Includes A in the additive score quadratic form.
//! - Implements score-form EM updates with their trace terms.
//! - Checks identifiability using expected information.
//! - AI steps use positivity constraints and likelihood backtracking.
//! - Boundary optima (var_a = 0) are solved on the va = 0 manifold and
//!   certified by the Karush-Kuhn-Tucker score condition, never clipped.
//!
//! Limitations:
//! - Dense O(n^3) implementation with explicit covariance/projection matrices.
//! - Requires full-column-rank X, n > p, and positive-definite A.
//! - Only the additive component admits a boundary optimum here; an exact
//!   zero residual variance is not a representable result for noisy
//!   observations and stays a failure.
//! - No standard errors are returned.
//! - Numerical convergence does not by itself establish scientific validity.
//!
//! ## Boundary semantics
//! The AI optimizer works in the open positive orthant, so a constrained
//! optimum at var_a = 0 manifests as line-search failure: no positive
//! Armijo step exists toward the wall. That failure triggers the boundary
//! analysis, which solves the reduced one-parameter problem L(0, var_e)
//! and accepts var_a = 0 exactly only when the KKT residual
//! s_a(0, ve*) * ve* is non-positive within the caller's tolerance (no
//! ascent available by increasing var_a). Interior trajectories are
//! untouched: healthy AI convergence never enters the boundary code.
//! Structural non-identifiability is decided before any of this by
//! `check_identifiable` and stays a failure.

use crate::pca_svd::{Matrix, Result, cholesky, dot, ensure_finite, solve, spd_inverse_logdet};

const DEFAULT_TOL: f64 = 1.0e-8;
const DEFAULT_MAX_ITER: usize = 100;

/// Relative dust threshold: an additive component at or below this fraction
/// of total variance triggers the KKT check for a boundary optimum. The
/// threshold only decides when to LOOK — the KKT residual decides. Below
/// 1e-12 relative, a component is rounding noise in both the likelihood and
/// any downstream MME conditioning, so with a certified KKT residual the
/// exact-zero boundary state is the resolved scientific answer.
const BOUNDARY_DUST_REL: f64 = 1.0e-12;

struct Problem {
    y: Vec<f64>,
    x: Matrix,
    k: Matrix,
    n: usize,
    q: usize,
}

struct State {
    p: Matrix,
    py: Vec<f64>,
    log_likelihood: f64,
}

fn problem(y: &[f64], x: &Matrix, z: &Matrix, a: &Matrix) -> Result<Problem> {
    let (n, p, q) = (x.rows(), x.cols(), z.cols());
    if y.len() != n || z.rows() != n || a.rows() != q || a.cols() != q || n <= p {
        return Err("invalid REML dimensions");
    }
    ensure_finite(y)?;
    cholesky(a)?;
    let k = z.mul(a)?.mul(&z.transpose()?)?;
    Ok(Problem {
        y: y.to_vec(),
        x: x.clone(),
        k,
        n,
        q,
    })
}

fn validate_controls(va: f64, ve: f64, tol: f64, max_iter: usize) -> Result<()> {
    if !va.is_finite() || !ve.is_finite() || va <= 0.0 || ve <= 0.0 {
        return Err("initial variances must be finite and positive");
    }
    if !tol.is_finite() || tol <= 0.0 || max_iter == 0 {
        return Err("invalid REML controls");
    }
    Ok(())
}

fn state(problem: &Problem, va: f64, ve: f64) -> Result<State> {
    let mut v = problem.k.scale(va)?;
    for i in 0..problem.n {
        v[(i, i)] += ve;
    }
    let (vi, logdet_v) = spd_inverse_logdet(&v)?;
    let vx = vi.mul(&problem.x)?;
    let xt_vx = problem.x.transpose()?.mul(&vx)?;
    let (fixed_inverse, logdet_fixed) = spd_inverse_logdet(&xt_vx)?;

    let correction = vx.mul(&fixed_inverse)?.mul(&vx.transpose()?)?;
    let p = vi.add_scaled(&correction, -1.0)?;
    let py = p.mv(&problem.y)?;

    // Additive constant omitted; it does not depend on variance components.
    let log_likelihood = -0.5 * (logdet_v + logdet_fixed + dot(&problem.y, &py));
    if !log_likelihood.is_finite() {
        return Err("nonfinite REML likelihood");
    }
    Ok(State {
        p,
        py,
        log_likelihood,
    })
}

/// tr(A B), not the Frobenius inner product unless symmetry permits it.
fn trace_product(a: &Matrix, b: &Matrix) -> f64 {
    let n = a.rows();
    (0..n)
        .map(|i| (0..n).map(|j| a[(i, j)] * b[(j, i)]).sum::<f64>())
        .sum()
}

fn derivatives(problem: &Problem, state: &State) -> Result<([f64; 2], Matrix)> {
    let kpy = problem.k.mv(&state.py)?;
    let pkpy = state.p.mv(&kpy)?;
    let ppy = state.p.mv(&state.py)?;
    let pk = state.p.mul(&problem.k)?;

    let score = [
        0.5 * (dot(&state.py, &kpy) - pk.trace()?),
        0.5 * (dot(&state.py, &state.py) - state.p.trace()?),
    ];

    let mut ai = Matrix::zeros(2, 2)?;
    ai[(0, 0)] = 0.5 * dot(&kpy, &pkpy);
    ai[(0, 1)] = 0.5 * dot(&kpy, &ppy);
    ai[(1, 0)] = ai[(0, 1)];
    ai[(1, 1)] = 0.5 * dot(&state.py, &ppy);
    ensure_finite(&score)?;
    ensure_finite(ai.as_slice())?;
    Ok((score, ai))
}

fn check_identifiable(problem: &Problem, state: &State) -> Result<()> {
    let pk = state.p.mul(&problem.k)?;
    let aa = 0.5 * trace_product(&pk, &pk);
    let ee = 0.5 * trace_product(&state.p, &state.p);
    let ae = 0.5 * trace_product(&pk, &state.p);

    if !aa.is_finite() || !ee.is_finite() || !ae.is_finite() || aa <= 0.0 || ee <= 0.0 {
        return Err("invalid REML information");
    }
    let correlation = (ae / aa.sqrt()) / ee.sqrt();
    if !correlation.is_finite() || 1.0 - correlation * correlation <= 1.0e-12 {
        return Err("variance components are not numerically identifiable");
    }
    Ok(())
}

pub fn estimate_variance_components(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a: &Matrix,
    var_a: &mut f64,
    var_e: &mut f64,
    tol: f64,
    max_iter: usize,
) -> Result<usize> {
    let outcome = estimate_constrained(y, x, z, a, *var_a, *var_e, tol, max_iter)?;
    *var_a = outcome.var_a;
    *var_e = outcome.var_e;
    Ok(outcome.iterations)
}

/// Constrained variance-component estimate. `boundary` is true only for a
/// KKT-certified var_a = 0 optimum (reported as exactly 0.0, never
/// clipped); `kkt_residual` is the dimensionless boundary residual
/// s_a(0, ve*) * ve* and is exactly 0.0 for interior solutions.
pub struct ConstrainedEstimate {
    pub var_a: f64,
    pub var_e: f64,
    pub iterations: usize,
    pub boundary: bool,
    pub kkt_residual: f64,
}

/// Maximize L(0, ve) over ve > 0 by Newton steps on the residual score,
/// reusing the two-component state/score machinery with var_a pinned at
/// exactly zero. Bounded by the caller's max_iter: total work stays within
/// twice the AI budget. Any failure preserves the caller's original error
/// context via the `original_error` pass-through — a failed reduced solve
/// never fabricates a boundary estimate.
fn solve_ve_at_zero_va(
    problem: &Problem,
    ve_init: f64,
    tol: f64,
    max_iter: usize,
    original_error: &'static str,
) -> Result<(f64, usize)> {
    let mut ve = ve_init;
    if !ve.is_finite() || ve <= 0.0 {
        return Err(original_error);
    }
    for iteration in 1..=max_iter {
        let current = state(problem, 0.0, ve).map_err(|_| original_error)?;
        let (score, ai) = derivatives(problem, &current).map_err(|_| original_error)?;
        if (score[1] * ve).abs() <= tol {
            return Ok((ve, iteration - 1));
        }
        let curvature = ai[(1, 1)];
        if !curvature.is_finite() || curvature <= 0.0 {
            return Err(original_error);
        }
        let old_ve = ve;
        // Newton step d = s / AI_ee; directional derivative s*d = s^2/AI_ee
        // is positive by the curvature check above.
        let directional_derivative = score[1] * (score[1] / curvature);
        let mut step = 1.0;
        let mut accepted = None;
        for _ in 0..60 {
            let next_ve = old_ve + step * score[1] / curvature;
            if next_ve.is_finite() && next_ve > 0.0 {
                if let Ok(next) = state(problem, 0.0, next_ve) {
                    if next.log_likelihood
                        >= current.log_likelihood + 1.0e-4 * step * directional_derivative
                    {
                        accepted = Some(next_ve);
                        break;
                    }
                }
            }
            step *= 0.5;
        }
        ve = accepted.ok_or(original_error)?;
        let change = ((ve - old_ve) / old_ve).abs();
        if change <= tol {
            let next = state(problem, 0.0, ve).map_err(|_| original_error)?;
            let (next_score, _) = derivatives(problem, &next).map_err(|_| original_error)?;
            if (next_score[1] * ve).abs() <= tol {
                return Ok((ve, iteration));
            }
            return Err(original_error);
        }
    }
    Err(original_error)
}

/// Solve the va = 0 constrained problem and certify it. The KKT condition
/// for the constrained optimum is s_a(0, ve*) <= 0: no ascent available by
/// increasing var_a. It is checked in ve-scaled (dimensionless) units
/// against the caller's own tolerance, the same magnitude as the AI
/// convergence criterion. Returns the caller's original error unless the
/// boundary is fully certified.
fn solve_boundary(
    problem: &Problem,
    ve_init: f64,
    tol: f64,
    max_iter: usize,
    original_error: &'static str,
) -> Result<(f64, usize, f64)> {
    let (ve_star, newton_iters) =
        solve_ve_at_zero_va(problem, ve_init, tol, max_iter, original_error)?;
    let at = state(problem, 0.0, ve_star).map_err(|_| original_error)?;
    let (score, _) = derivatives(problem, &at).map_err(|_| original_error)?;
    let kkt_residual = score[0] * ve_star;
    if !kkt_residual.is_finite() {
        return Err(original_error);
    }
    if kkt_residual <= tol {
        Ok((ve_star, newton_iters, kkt_residual))
    } else {
        // Ascent remains available in +var_a: not a boundary optimum.
        Err(original_error)
    }
}

/// Attempt the certified var_a = 0 boundary optimum after the
/// open-orthant AI optimizer cannot proceed (`original_error` names the
/// AI failure: exhausted line search, singular/non-PD information, or
/// non-ascent direction). Either returns the certified boundary estimate
/// or the original AI error — never a third invented outcome.
fn boundary_from(
    problem: &Problem,
    ve_at_failure: f64,
    tol: f64,
    max_iter: usize,
    ai_iterations: usize,
    original_error: &'static str,
) -> Result<ConstrainedEstimate> {
    let (ve_star, newton_iters, kkt) =
        solve_boundary(problem, ve_at_failure, tol, max_iter, original_error)?;
    Ok(ConstrainedEstimate {
        var_a: 0.0,
        var_e: ve_star,
        iterations: ai_iterations + newton_iters,
        boundary: true,
        kkt_residual: kkt,
    })
}

pub fn estimate_constrained(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a: &Matrix,
    init_a: f64,
    init_e: f64,
    tol: f64,
    max_iter: usize,
) -> Result<ConstrainedEstimate> {
    validate_controls(init_a, init_e, tol, max_iter)?;
    let problem = problem(y, x, z, a)?;
    let initial = state(&problem, init_a, init_e)?;
    check_identifiable(&problem, &initial)?;

    let mut var_a = init_a;
    let mut var_e = init_e;
    // Interior AI loop: the previously tested step sequence. Every exit
    // that cannot proceed in the open orthant (degenerate information,
    // non-ascent direction, exhausted line search) routes through the
    // certify-or-keep boundary analysis; interior convergence routes
    // through the dust check. Healthy trajectories never enter either.
    for iteration in 1..=max_iter {
        let current = state(&problem, var_a, var_e)?;
        let (score, ai) = derivatives(&problem, &current)?;

        // Approximate convergence in log-variance coordinates.
        let scaled_score = (score[0] * var_a).abs().max((score[1] * var_e).abs());
        if scaled_score <= tol {
            return finish_interior(&problem, var_a, var_e, tol, max_iter, iteration - 1);
        }

        // AI Newton direction. The information matrix can degenerate
        // exactly where the boundary optimum lives (no signal left for
        // the additive component), so direction failure routes through
        // the same certify-or-keep boundary analysis as an exhausted
        // line search.
        let delta = match cholesky(&ai).and_then(|_| solve(&ai, &score)) {
            Ok(delta) => delta,
            Err(ai_error) => {
                return boundary_from(&problem, var_e, tol, max_iter, iteration, ai_error);
            }
        };
        let old_a = var_a;
        let old_e = var_e;
        let directional_derivative = dot(&score, &delta);
        if !directional_derivative.is_finite() || directional_derivative <= 0.0 {
            return boundary_from(
                &problem,
                var_e,
                tol,
                max_iter,
                iteration,
                "invalid AI-REML ascent direction",
            );
        }

        let mut step = 1.0;
        let mut accepted = None;
        for _ in 0..60 {
            let next_a = old_a + step * delta[0];
            let next_e = old_e + step * delta[1];

            if next_a.is_finite() && next_e.is_finite() && next_a > 0.0 && next_e > 0.0 {
                if let Ok(next) = state(&problem, next_a, next_e) {
                    if next.log_likelihood
                        >= current.log_likelihood + 1.0e-4 * step * directional_derivative
                    {
                        accepted = Some((next_a, next_e));
                        break;
                    }
                }
            }
            step *= 0.5;
        }

        let (next_a, next_e) = match accepted {
            Some(pair) => pair,
            None => {
                // Positivity wall: no Armijo ascent exists in the open
                // positive orthant. The constrained optimum may sit on
                // the var_a = 0 manifold — certify it or keep the
                // original failure.
                return boundary_from(
                    &problem,
                    var_e,
                    tol,
                    max_iter,
                    iteration,
                    "AI-REML line search failed",
                );
            }
        };
        var_a = next_a;
        var_e = next_e;

        let change = ((next_a - old_a) / old_a)
            .abs()
            .max(((next_e - old_e) / old_e).abs());

        if change <= tol {
            let next = state(&problem, next_a, next_e)?;
            let (next_score, _) = derivatives(&problem, &next)?;
            let score_size = (next_score[0] * next_a)
                .abs()
                .max((next_score[1] * next_e).abs());
            if score_size <= tol {
                return finish_interior(&problem, next_a, next_e, tol, max_iter, iteration);
            }
            return Err("AI-REML stalled before score convergence");
        }
    }
    Err("AI-REML did not converge")
}

/// Resolve an interior AI convergence into the reported estimate. A
/// numerically-dust additive component (at or below BOUNDARY_DUST_REL of
/// total variance) triggers the KKT check: with a certified residual the
/// exact-zero boundary state is reported instead of unconditionable dust;
/// without certification the interior values stand as converged (flat
/// likelihood, honestly labeled interior).
fn finish_interior(
    problem: &Problem,
    var_a: f64,
    var_e: f64,
    tol: f64,
    max_iter: usize,
    ai_iterations: usize,
) -> Result<ConstrainedEstimate> {
    let interior = ConstrainedEstimate {
        var_a,
        var_e,
        iterations: ai_iterations,
        boundary: false,
        kkt_residual: 0.0,
    };
    if var_a > 0.0 && var_a <= BOUNDARY_DUST_REL * (var_a + var_e) {
        if let Ok((ve_star, newton_iters, kkt)) = solve_boundary(
            problem,
            var_e,
            tol,
            max_iter,
            "AI-REML stalled before score convergence",
        ) {
            return Ok(ConstrainedEstimate {
                var_a: 0.0,
                var_e: ve_star,
                iterations: ai_iterations + newton_iters,
                boundary: true,
                kkt_residual: kkt,
            });
        }
    }
    Ok(interior)
}

pub fn ai_reml(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a: &Matrix,
    var_a: &mut f64,
    var_e: &mut f64,
) -> Result<usize> {
    estimate_variance_components(y, x, z, a, var_a, var_e, DEFAULT_TOL, DEFAULT_MAX_ITER)
}

pub fn em_reml(
    y: &[f64],
    x: &Matrix,
    z: &Matrix,
    a: &Matrix,
    var_a: &mut f64,
    var_e: &mut f64,
    max_iter: usize,
) -> Result<usize> {
    validate_controls(*var_a, *var_e, DEFAULT_TOL, max_iter)?;
    let problem = problem(y, x, z, a)?;
    let initial = state(&problem, *var_a, *var_e)?;
    check_identifiable(&problem, &initial)?;

    for iteration in 1..=max_iter {
        let current = state(&problem, *var_a, *var_e)?;
        let (score, _) = derivatives(&problem, &current)?;
        let old_a = *var_a;
        let old_e = *var_e;

        if (score[0] * old_a).abs().max((score[1] * old_e).abs()) <= DEFAULT_TOL {
            return Ok(iteration - 1);
        }

        // Equivalent to conditional-second-moment EM updates.
        let next_a = old_a + 2.0 * old_a * old_a * score[0] / problem.q as f64;
        let next_e = old_e + 2.0 * old_e * old_e * score[1] / problem.n as f64;

        if !next_a.is_finite() || !next_e.is_finite() || next_a <= 0.0 || next_e <= 0.0 {
            return Err("EM update reached an invalid variance boundary");
        }

        let next = state(&problem, next_a, next_e)?;
        let rounding_allowance = 1.0e-10 * (1.0 + current.log_likelihood.abs());
        if next.log_likelihood + rounding_allowance < current.log_likelihood {
            return Err("EM likelihood decreased beyond numerical tolerance");
        }

        *var_a = next_a;
        *var_e = next_e;

        let change = ((next_a - old_a) / old_a)
            .abs()
            .max(((next_e - old_e) / old_e).abs());
        if change <= DEFAULT_TOL {
            let (next_score, _) = derivatives(&problem, &next)?;
            if (next_score[0] * next_a)
                .abs()
                .max((next_score[1] * next_e).abs())
                <= DEFAULT_TOL
            {
                return Ok(iteration);
            }
        }
    }
    Err("EM-REML did not converge")
}
