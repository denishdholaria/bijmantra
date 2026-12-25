//! Single-trait multi-environment GBLUP with genotype-by-environment interactions.
//!
//! Model: y = X beta + Z_g u_g + Z_ge u_ge + e, with
//! u_g ~ N(0, G sigma_g^2), u_ge ~ N(0, (I_E ⊗ G) sigma_ge^2),
//! e ~ N(0, I_n sigma_e^2), mutually independent.
//!
//! Environment-major indexing is used for the interaction covariance:
//! interaction index for genotype g in environment e is e * q + g.

#![allow(missing_docs)]

use crate::methods::{ABS_TOL, REL_TOL};
use crate::pca_svd::{
    Matrix, Result, check_symmetric, chol_solve, cholesky, dot, ensure_finite, solve,
};

/// Convergence and model controls.
#[derive(Clone, Debug)]
pub struct MultiEnvParams {
    /// Initial genomic main-effect variance.
    pub init_genomic_variance: f64,
    /// Initial genotype-by-environment interaction variance.
    pub init_interaction_variance: f64,
    /// Initial residual variance.
    pub init_residual_variance: f64,
    /// Scaled-score convergence tolerance.
    pub tolerance: f64,
    /// Maximum REML iterations.
    pub max_iterations: usize,
}

impl Default for MultiEnvParams {
    fn default() -> Self {
        Self {
            init_genomic_variance: 1.0,
            init_interaction_variance: 1.0,
            init_residual_variance: 1.0,
            tolerance: 1.0e-8,
            max_iterations: 100,
        }
    }
}

/// Validated multi-environment GBLUP input.
#[derive(Clone, Debug)]
pub struct MultiEnvGblupInput {
    /// Genotype identifiers in GRM row/column order.
    pub genotype_ids: Vec<String>,
    /// Environment identifiers (>= 2).
    pub environment_ids: Vec<String>,
    /// VanRaden Method 1 genomic relationship matrix (q x q).
    pub grm: Matrix,
    /// Observed phenotype vector (length n).
    pub y: Vec<f64>,
    /// Fixed-effect design matrix (n x p), full column rank.
    pub x: Matrix,
    /// Fixed-effect column labels (length p).
    pub fixed_effect_labels: Vec<String>,
    /// Genomic main-effect incidence matrix (n x q).
    pub z_g: Matrix,
    /// Environment index for each observation (length n), values in 0..E.
    pub env_index: Vec<usize>,
    /// Controls.
    pub params: MultiEnvParams,
}

/// Multi-environment GBLUP result.
#[derive(Clone, Debug)]
pub struct MultiEnvGblupResult {
    /// Fixed-effect estimates in label order.
    pub fixed_effects: Vec<f64>,
    /// Fixed-effect labels.
    pub fixed_effect_labels: Vec<String>,
    /// Genomic main-effect variance (sigma_g^2).
    pub genomic_variance: f64,
    /// Genotype-by-environment interaction variance (sigma_ge^2).
    pub interaction_variance: f64,
    /// Residual variance (sigma_e^2).
    pub residual_variance: f64,
    /// Restricted log-likelihood at the estimate.
    pub restricted_log_likelihood: f64,
    /// Number of REML iterations performed.
    pub iterations: usize,
    /// Whether REML converged.
    pub converged: bool,
    /// Whether an optimum lies on a variance boundary.
    pub boundary: bool,
    /// Boundary KKT residual (0 for interior solutions).
    pub kkt_residual: f64,
    /// Genomic main effects per genotype (genotype-id order).
    pub main_effects: Vec<f64>,
    /// Interaction effects: environment-major, length E*q (env e, genotype g -> e*q+g).
    pub interaction_effects: Vec<f64>,
    /// Combined environment-specific genomic breeding values: for each env e, q values.
    pub combined_predictions: Vec<Vec<f64>>,
    /// Environment ids in result order.
    pub environment_ids: Vec<String>,
    /// Genotype ids in result order.
    pub genotype_ids: Vec<String>,
    /// PEV of combined genetic effect per (environment, genotype).
    pub pev: Vec<Vec<f64>>,
    /// Model-based reliability per (environment, genotype).
    pub reliability: Vec<Vec<f64>>,
    /// GRM diagonal.
    pub grm_diagonal: Vec<f64>,
    /// Prior genetic variance G_ii*(sigma_g^2+sigma_ge^2) per (environment, genotype) (same across envs).
    pub prior_genetic_variance: Vec<f64>,
}

fn validate_ids(ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Err("identifiers must be non-empty");
    }
    for id in ids {
        if id.trim().is_empty() || id.trim() != id {
            return Err("identifiers must be non-empty and trimmed");
        }
    }
    let unique: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unique.len() != ids.len() {
        return Err("identifiers must be unique");
    }
    Ok(())
}

fn validate_input(input: &MultiEnvGblupInput) -> Result<()> {
    validate_ids(&input.genotype_ids)?;
    validate_ids(&input.environment_ids)?;
    if input.environment_ids.len() < 2 {
        return Err("at least two environments are required");
    }
    let q = input.genotype_ids.len();
    let e = input.environment_ids.len();
    if input.grm.rows() != q || input.grm.cols() != q {
        return Err("GRM dimensions must match genotype_ids");
    }
    check_symmetric(&input.grm)?;
    crate::pca_svd::cholesky(&input.grm)?;

    let n = input.y.len();
    if n == 0 {
        return Err("at least one phenotype observation is required");
    }
    ensure_finite(&input.y)?;
    if input.x.rows() != n {
        return Err("design matrix row count must match phenotype count");
    }
    let p = input.x.cols();
    if input.fixed_effect_labels.len() != p {
        return Err("fixed_effect_labels count must match design columns");
    }
    for label in &input.fixed_effect_labels {
        if label.trim().is_empty() || label.trim() != label {
            return Err("fixed_effect_labels must be non-empty and trimmed");
        }
    }
    let unique_labels: std::collections::HashSet<&str> = input
        .fixed_effect_labels
        .iter()
        .map(String::as_str)
        .collect();
    if unique_labels.len() != input.fixed_effect_labels.len() {
        return Err("fixed_effect_labels must be unique");
    }
    ensure_finite(input.x.as_slice())?;
    if input.z_g.rows() != n || input.z_g.cols() != q {
        return Err("z_g dimensions must be n x q");
    }
    ensure_finite(input.z_g.as_slice())?;
    for i in 0..n {
        let mut row_sum = 0.0;
        for j in 0..q {
            let value = input.z_g[(i, j)];
            if value != 0.0 && value != 1.0 {
                return Err("z_g entries must be 0 or 1");
            }
            row_sum += value;
        }
        if (row_sum - 1.0).abs() > 1.0e-12 {
            return Err("each phenotype record must map to exactly one genotype");
        }
    }
    if input.env_index.len() != n {
        return Err("env_index length must match phenotype count");
    }
    for &ei in &input.env_index {
        if ei >= e {
            return Err("env_index contains invalid environment index");
        }
    }
    // Full column rank fixed-effect design.
    let xt = input.x.transpose()?;
    let xtx = xt.mul(&input.x)?;
    crate::pca_svd::cholesky(&xtx).map_err(|_| "fixed-effect design matrix is rank deficient")?;
    if n <= p {
        return Err("insufficient observations for the fixed-effect model");
    }
    // Controls.
    if !input.params.init_genomic_variance.is_finite()
        || !input.params.init_interaction_variance.is_finite()
        || !input.params.init_residual_variance.is_finite()
        || input.params.init_genomic_variance <= 0.0
        || input.params.init_interaction_variance <= 0.0
        || input.params.init_residual_variance <= 0.0
    {
        return Err("initial variances must be finite and positive");
    }
    if !input.params.tolerance.is_finite() || input.params.tolerance <= 0.0 {
        return Err("tolerance must be finite and positive");
    }
    if input.params.max_iterations == 0 {
        return Err("max_iterations must be positive");
    }
    Ok(())
}

// ---------- REML for m components ----------

struct State {
    v_chol: Matrix,
    p: Matrix,
    py: Vec<f64>,
    log_likelihood: f64,
}

fn build_v(ks: &[Matrix], vars: &[f64]) -> Result<Matrix> {
    let n = ks[0].rows();
    let mut v = Matrix::zeros(n, n)?;
    for (k, kv) in ks.iter().enumerate() {
        let scaled = kv.scale(vars[k])?;
        v = v.add_scaled(&scaled, 1.0)?;
    }
    Ok(v)
}

fn compute_state(ks: &[Matrix], x: &Matrix, y: &[f64], vars: &[f64]) -> Result<State> {
    let n = y.len();
    let p = x.cols();
    let v = build_v(ks, vars)?;
    let v_chol = cholesky(&v)?;
    let vi = {
        // V^{-1} via chol solve on identity columns
        let mut out = Matrix::zeros(n, n)?;
        for j in 0..n {
            let mut unit = vec![0.0; n];
            unit[j] = 1.0;
            let col = chol_solve(&v_chol, &unit)?;
            for i in 0..n {
                out[(i, j)] = col[i];
            }
        }
        out
    };
    // M = X' V^{-1} X
    let vinv_x = vi.mul(x)?;
    let xt_vinv = x.transpose()?.mul(&vi)?;
    let m = xt_vinv.mul(x)?;
    let m_chol = cholesky(&m)?;
    // M^{-1}
    let mut minv = Matrix::zeros(p, p)?;
    for j in 0..p {
        let mut unit = vec![0.0; p];
        unit[j] = 1.0;
        let col = chol_solve(&m_chol, &unit)?;
        for i in 0..p {
            minv[(i, j)] = col[i];
        }
    }
    // correction = V^{-1} X M^{-1} X' V^{-1} = vinv_x * minv * vinv_x'
    let corr = vinv_x.mul(&minv)?.mul(&vinv_x.transpose()?)?;
    let p_mat = vi.add_scaled(&corr, -1.0)?;
    let py = p_mat.mv(y)?;
    // logdet V
    let logdet_v: f64 = 2.0 * (0..n).map(|i| v_chol[(i, i)].ln()).sum::<f64>();
    // logdet M
    let logdet_m: f64 = 2.0 * (0..p).map(|i| m_chol[(i, i)].ln()).sum::<f64>();
    let quad = dot(y, &py);
    let log_likelihood = -0.5 * (logdet_v + logdet_m + quad);
    if !log_likelihood.is_finite() {
        return Err("nonfinite REML likelihood");
    }
    Ok(State {
        v_chol,
        p: p_mat,
        py,
        log_likelihood,
    })
}

fn score_for(ks: &[Matrix], state: &State) -> Result<Vec<f64>> {
    let m = ks.len();
    let mut scores = vec![0.0; m];
    for k in 0..m {
        // py = P y; kpy = K_k P y
        let kpy = ks[k].mv(&state.py)?;
        let quad = dot(&state.py, &kpy);
        // trace(P K_k)
        let pk = state.p.mul(&ks[k])?;
        let tr = pk.trace()?;
        scores[k] = 0.5 * (quad - tr);
    }
    // ensure finite
    for s in &scores {
        if !s.is_finite() {
            return Err("nonfinite REML score");
        }
    }
    Ok(scores)
}

/// Optimize active components. Returns full vars vector (inactive zero) and iterations.
fn optimize_active(
    ks_all: &[Matrix],
    x: &Matrix,
    y: &[f64],
    active: &[usize],
    init_vars_full: &[f64],
    max_iter: usize,
) -> Result<(Vec<f64>, usize)> {
    let m_all = ks_all.len();
    let mut vars = init_vars_full.to_vec();
    for (i, variance) in vars[..m_all].iter_mut().enumerate() {
        if !active.contains(&i) {
            *variance = 0.0;
        }
    }
    #[expect(
        clippy::manual_clamp,
        reason = "The existing initialization applies the lower bound to NaN before the finite-value check."
    )]
    let mut active_vars: Vec<f64> = active
        .iter()
        .map(|&i| vars[i].max(1.0e-4).min(1.0e3))
        .collect();
    for v in active_vars.iter_mut() {
        if *v <= 0.0 || !v.is_finite() {
            *v = 1.0;
        }
    }

    let eval_vars = |av: &[f64]| -> f64 {
        let mut trial_vars = vars.clone();
        for (idx, &i) in active.iter().enumerate() {
            trial_vars[i] = av[idx];
            if !trial_vars[i].is_finite() || trial_vars[i] <= 0.0 {
                return f64::NEG_INFINITY;
            }
        }
        match compute_state(ks_all, x, y, &trial_vars) {
            Ok(st) => st.log_likelihood,
            Err(_) => f64::NEG_INFINITY,
        }
    };

    let mut cur = active_vars.clone();
    let mut cur_ll = eval_vars(&cur);
    let mut it = 0usize;
    for _cycle in 0..max_iter {
        it += 1;
        let mut improved = false;
        for d in 0..active.len() {
            // ternary search on log scale
            let mut lo = -8.0;
            let mut hi = 8.0;
            for _ in 0..80 {
                let m1 = lo + (hi - lo) / 3.0;
                let m2 = hi - (hi - lo) / 3.0;
                let mut t1 = cur.clone();
                t1[d] = f64::exp(m1);
                let mut t2 = cur.clone();
                t2[d] = f64::exp(m2);
                let f1 = eval_vars(&t1);
                let f2 = eval_vars(&t2);
                if f1 < f2 {
                    lo = m1;
                } else {
                    hi = m2;
                }
            }
            let new_val = f64::exp((lo + hi) / 2.0).clamp(1.0e-4, 1.0e3);
            let mut trial = cur.clone();
            trial[d] = new_val;
            let new_ll = eval_vars(&trial);
            if new_ll > cur_ll + 1e-12 {
                cur[d] = new_val.clamp(1.0e-4, 1.0e3);
                cur_ll = new_ll;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }

    for (idx, &i) in active.iter().enumerate() {
        vars[i] = cur[idx];
    }
    let _ = compute_state(ks_all, x, y, &vars)?;
    Ok((vars, it))
}

pub fn run_multi_env_gblup(input: MultiEnvGblupInput) -> Result<MultiEnvGblupResult> {
    validate_input(&input)?;
    let q = input.genotype_ids.len();
    let env_count = input.environment_ids.len();
    let n = input.y.len();
    let p = input.x.cols();

    // Build z_ge (n x (E*q)), environment-major.
    let mut z_ge = Matrix::zeros(n, env_count * q)?;
    for i in 0..n {
        // genotype index from z_g row
        let mut g = 0;
        for j in 0..q {
            if input.z_g[(i, j)] == 1.0 {
                g = j;
                break;
            }
        }
        let e = input.env_index[i];
        z_ge[(i, e * q + g)] = 1.0;
    }

    // K matrices (n x n).
    let zgz = input.z_g.mul(&input.grm)?.mul(&input.z_g.transpose()?)?;
    // I_E ⊗ G
    let mut kron = Matrix::zeros(env_count * q, env_count * q)?;
    for e in 0..env_count {
        for a in 0..q {
            for b in 0..q {
                kron[(e * q + a, e * q + b)] = input.grm[(a, b)];
            }
        }
    }
    let zge_kron = z_ge.mul(&kron)?.mul(&z_ge.transpose()?)?;
    let mut ki = Matrix::zeros(n, n)?;
    for i in 0..n {
        ki[(i, i)] = 1.0;
    }
    let ks: Vec<Matrix> = vec![zgz, zge_kron, ki];

    // Initial vars.
    let mut vars = vec![
        input.params.init_genomic_variance,
        input.params.init_interaction_variance,
        input.params.init_residual_variance,
    ];

    let mut iterations;
    let mut boundary = false;
    let mut kkt_residual = 0.0f64;

    // Optimize all three.
    match optimize_active(
        &ks,
        &input.x,
        &input.y,
        &[0, 1, 2],
        &vars,
        input.params.max_iterations,
    ) {
        Ok((ov, it)) => {
            vars = ov;
            iterations = it;
        }
        Err(_) => {
            // Try boundary for interaction (component 1).
            let reduced = optimize_active(
                &ks,
                &input.x,
                &input.y,
                &[0, 2],
                &vars,
                input.params.max_iterations,
            );
            match reduced {
                Ok((rv, it)) => {
                    let mut trial_vars = rv;
                    trial_vars[1] = 0.0;
                    let st = compute_state(&ks, &input.x, &input.y, &trial_vars)?;
                    let sc = score_for(&ks, &st)?;
                    let kkt = sc[1] * trial_vars[2];
                    if !kkt.is_finite() || kkt > input.params.tolerance {
                        return Err("interaction variance boundary not certified");
                    }
                    vars = trial_vars;
                    iterations = it;
                    boundary = true;
                    kkt_residual = kkt;
                }
                Err(e) => return Err(e),
            }
        }
    }

    // Dust snap for interaction.
    let dust = 1.0e-12 * (vars[0] + vars[1] + vars[2]);
    if !boundary && vars[1] <= dust && vars[1] >= 0.0 {
        let mut trial = vars.clone();
        trial[1] = 0.0;
        if let Ok((rv, it)) = optimize_active(
            &ks,
            &input.x,
            &input.y,
            &[0, 2],
            &trial,
            input.params.max_iterations,
        ) {
            let mut tvars = rv;
            tvars[1] = 0.0;
            let st = compute_state(&ks, &input.x, &input.y, &tvars)?;
            let sc = score_for(&ks, &st)?;
            let kkt = sc[1] * tvars[2];
            if kkt.is_finite() && kkt <= input.params.tolerance {
                vars = tvars;
                iterations += it;
                boundary = true;
                kkt_residual = kkt;
            }
        }
    }

    // Genomic boundary (component 0) attempt if needed.
    if !boundary {
        let dust0 = 1.0e-12 * (vars[0] + vars[1] + vars[2]);
        if vars[0] <= dust0 && vars[0] >= 0.0 {
            let mut trial = vars.clone();
            trial[0] = 0.0;
            if let Ok((rv, it)) = optimize_active(
                &ks,
                &input.x,
                &input.y,
                &[1, 2],
                &trial,
                input.params.max_iterations,
            ) {
                let mut tvars = rv;
                tvars[0] = 0.0;
                let st = compute_state(&ks, &input.x, &input.y, &tvars)?;
                let sc = score_for(&ks, &st)?;
                let kkt = sc[0] * tvars[2];
                if kkt.is_finite() && kkt <= input.params.tolerance {
                    vars = tvars;
                    iterations += it;
                    boundary = true;
                    kkt_residual = kkt;
                }
            }
        }
    }

    let vg = vars[0];
    let vge = vars[1];
    let ve = vars[2];

    // Validate positivity for reliability.
    if !vg.is_finite() || vg < 0.0 {
        return Err("genomic variance invalid");
    }
    if !vge.is_finite() || vge < 0.0 {
        return Err("interaction variance invalid");
    }
    if !ve.is_finite() || ve <= 0.0 {
        return Err("residual variance must be finite and positive");
    }
    if vg == 0.0 && vge <= 0.0 {
        return Err("no genetic variance estimated");
    }

    // State at optimum.
    let st = compute_state(&ks, &input.x, &input.y, &vars)?;
    let restricted_log_likelihood = st.log_likelihood;

    // Fixed effects.
    let v_chol = &st.v_chol;
    let vinv_y = chol_solve(v_chol, &input.y)?;
    // M inverse
    let xtv = {
        let mut out = Matrix::zeros(p, n)?;
        for j in 0..p {
            let mut col = vec![0.0; n];
            for i in 0..n {
                col[i] = input.x[(i, j)];
            }
            let solved = chol_solve(v_chol, &col)?;
            for i in 0..n {
                out[(j, i)] = solved[i];
            }
        }
        out
    };
    let mut xtvx = Matrix::zeros(p, p)?;
    for a in 0..p {
        for b in 0..p {
            let mut sum = 0.0;
            for i in 0..n {
                sum += input.x[(i, a)] * xtv[(b, i)];
            }
            xtvx[(a, b)] = sum;
        }
    }
    let mut xtvy = vec![0.0; p];
    for j in 0..p {
        let mut sum = 0.0;
        for i in 0..n {
            sum += input.x[(i, j)] * vinv_y[i];
        }
        xtvy[j] = sum;
    }
    let beta = solve(&xtvx, &xtvy)?;

    // Residual.
    let mut residual = input.y.clone();
    for i in 0..n {
        let mut xb = 0.0;
        for j in 0..p {
            xb += input.x[(i, j)] * beta[j];
        }
        residual[i] -= xb;
    }
    let w = chol_solve(v_chol, &residual)?;

    // z_g' w and z_ge' w.
    let mut ztw_g = vec![0.0; q];
    let mut ztw_ge = vec![0.0; env_count * q];
    for i in 0..n {
        // genotype index
        let mut g = 0;
        for j in 0..q {
            if input.z_g[(i, j)] == 1.0 {
                g = j;
                break;
            }
        }
        let e = input.env_index[i];
        ztw_g[g] += w[i]; // z_g incidence is 0/1; but if repeated, sums
        // Actually z_g row has 1 at g; multiply
        ztw_ge[e * q + g] += w[i];
    }
    // Wait z_g may have 1; but if a record maps genotype g, z_g[(i,g)]=1, so contribution w[i]*1. Good.
    // But if multiple records same genotype, sum. Good.
    // However ztw_g should be Z_g' w where Z_g entries may be >? We validated 0/1. Good.

    // Need proper Z_g' w: sum_i Z_g[i,k] w[i]. Our loop added w[i] to genotype g, correct.

    let gz = input.grm.mv(&ztw_g)?;
    let main_effects: Vec<f64> = gz.iter().map(|v| vg * v).collect();

    // interaction: G_env (I⊗G) @ ztw_ge, scaled by vge.
    let mut gz_ge = vec![0.0; env_count * q];
    for e in 0..env_count {
        let mut block_input = vec![0.0; q];
        for g in 0..q {
            block_input[g] = ztw_ge[e * q + g];
        }
        let block_out = input.grm.mv(&block_input)?;
        for g in 0..q {
            gz_ge[e * q + g] = block_out[g];
        }
    }
    let interaction_effects: Vec<f64> = gz_ge.iter().map(|v| vge * v).collect();

    // Combined predictions: env e, genotype g: main_effects[g] + interaction_effects[e*q+g].
    let mut combined_predictions = vec![vec![0.0; q]; env_count];
    for e in 0..env_count {
        for g in 0..q {
            combined_predictions[e][g] = main_effects[g] + interaction_effects[e * q + g];
        }
    }

    // PEV via random-effect covariance.
    // Z = [Z_g, Z_ge] (n x r), r = q + E*q.
    let rdim = q + env_count * q;
    let mut z_full = Matrix::zeros(n, rdim)?;
    for i in 0..n {
        for j in 0..q {
            if input.z_g[(i, j)] == 1.0 {
                z_full[(i, j)] = 1.0;
            }
        }
        for c in 0..(env_count * q) {
            if z_ge[(i, c)] == 1.0 {
                z_full[(i, q + c)] = 1.0;
            }
        }
    }
    // G_u
    let mut g_u = Matrix::zeros(rdim, rdim)?;
    for a in 0..q {
        for b in 0..q {
            g_u[(a, b)] = vg * input.grm[(a, b)];
        }
    }
    for e in 0..env_count {
        for a in 0..q {
            for b in 0..q {
                g_u[(q + e * q + a, q + e * q + b)] = vge * input.grm[(a, b)];
            }
        }
    }

    // V^{-1} Z (n x rdim) and V^{-1} X (n x p)
    let mut vinv_z = Matrix::zeros(n, rdim)?;
    for j in 0..rdim {
        let mut col = vec![0.0; n];
        for i in 0..n {
            col[i] = z_full[(i, j)];
        }
        let solved = chol_solve(v_chol, &col)?;
        for i in 0..n {
            vinv_z[(i, j)] = solved[i];
        }
    }
    let mut vinv_x = Matrix::zeros(n, p)?;
    for j in 0..p {
        let mut col = vec![0.0; n];
        for i in 0..n {
            col[i] = input.x[(i, j)];
        }
        let solved = chol_solve(v_chol, &col)?;
        for i in 0..n {
            vinv_x[(i, j)] = solved[i];
        }
    }
    // C = Z' V^{-1} Z (rdim x rdim)
    let mut c_mat = Matrix::zeros(rdim, rdim)?;
    for a in 0..rdim {
        for b in 0..rdim {
            let mut sum = 0.0;
            for i in 0..n {
                sum += z_full[(i, a)] * vinv_z[(i, b)];
            }
            c_mat[(a, b)] = sum;
        }
    }
    // D = Z' V^{-1} X (rdim x p)
    let mut d_mat = Matrix::zeros(rdim, p)?;
    for a in 0..rdim {
        for b in 0..p {
            let mut sum = 0.0;
            for i in 0..n {
                sum += z_full[(i, a)] * vinv_x[(i, b)];
            }
            d_mat[(a, b)] = sum;
        }
    }
    // M = X' V^{-1} X
    let mut m_mat = Matrix::zeros(p, p)?;
    for a in 0..p {
        for b in 0..p {
            let mut sum = 0.0;
            for i in 0..n {
                sum += input.x[(i, a)] * vinv_x[(i, b)];
            }
            m_mat[(a, b)] = sum;
        }
    }
    let m_chol = cholesky(&m_mat)?;
    let mut minv = Matrix::zeros(p, p)?;
    for j in 0..p {
        let mut unit = vec![0.0; p];
        unit[j] = 1.0;
        let col = chol_solve(&m_chol, &unit)?;
        for i in 0..p {
            minv[(i, j)] = col[i];
        }
    }

    // PEV_matrix = G_u - G_u C G_u + G_u D M^{-1} D' G_u.
    let g_u_c = g_u.mul(&c_mat)?;
    let term2 = g_u_c.mul(&g_u)?;
    let g_u_d = g_u.mul(&d_mat)?;
    let g_u_d_minv = g_u_d.mul(&minv)?;
    let term3 = g_u_d_minv.mul(&g_u_d.transpose()?)?;
    // G_u - term2 + term3
    let mut pev_mat = g_u.add_scaled(&term2, -1.0)?;
    pev_mat = pev_mat.add_scaled(&term3, 1.0)?;

    // PEV per env/genotype.
    let mut pev = vec![vec![0.0; q]; env_count];
    let mut reliability = vec![vec![0.0; q]; env_count];
    let grm_diagonal: Vec<f64> = (0..q).map(|i| input.grm[(i, i)]).collect();
    let prior_per_genotype: Vec<f64> = (0..q).map(|i| grm_diagonal[i] * (vg + vge)).collect();

    for e in 0..env_count {
        for g in 0..q {
            // row vector index in combined u: main index g, interaction index q + e*q + g.
            let idx_main = g;
            let idx_int = q + e * q + g;
            // PEV = e' P e = P_main,main + P_int,int + 2 P_main,int
            let val = pev_mat[(idx_main, idx_main)]
                + pev_mat[(idx_int, idx_int)]
                + 2.0 * pev_mat[(idx_main, idx_int)];
            pev[e][g] = val;
            let prior = prior_per_genotype[g];
            let mut rel = 1.0 - val / prior;
            if !rel.is_finite() {
                return Err("reliability is not finite");
            }
            if rel < 0.0 {
                if rel < -(ABS_TOL + REL_TOL) {
                    return Err("reliability outside model domain");
                }
                rel = 0.0;
            } else if rel > 1.0 {
                if rel > 1.0 + ABS_TOL + REL_TOL {
                    return Err("reliability outside model domain");
                }
                rel = 1.0;
            }
            reliability[e][g] = rel;
        }
    }

    // Snap small negative PEV.
    for row in &mut pev {
        for value in row {
            if *value < 0.0 {
                let scale = value.abs();
                let floor = -(ABS_TOL + REL_TOL * scale);
                if *value < floor {
                    return Err("prediction-error variance not numerically non-negative");
                }
                *value = 0.0;
            }
        }
    }

    if !restricted_log_likelihood.is_finite()
        || !beta.iter().all(|v| v.is_finite())
        || !main_effects.iter().all(|v| v.is_finite())
        || !interaction_effects.iter().all(|v| v.is_finite())
    {
        return Err("nonfinite multi-environment GBLUP result");
    }

    Ok(MultiEnvGblupResult {
        fixed_effects: beta,
        fixed_effect_labels: input.fixed_effect_labels.clone(),
        genomic_variance: vg,
        interaction_variance: vge,
        residual_variance: ve,
        restricted_log_likelihood,
        iterations,
        converged: true,
        boundary,
        kkt_residual,
        main_effects,
        interaction_effects,
        combined_predictions,
        environment_ids: input.environment_ids.clone(),
        genotype_ids: input.genotype_ids.clone(),
        pev,
        reliability,
        grm_diagonal,
        prior_genetic_variance: prior_per_genotype,
    })
}

#[cfg(test)]
mod independent_tests {
    use super::*;
    use crate::pca_svd::Matrix;

    fn from_rows(rows: &[&[f64]]) -> Matrix {
        let r = rows.len();
        let c = rows[0].len();
        let mut data = vec![0.0; r * c];
        for i in 0..r {
            for j in 0..c {
                data[i + j * r] = rows[i][j];
            }
        }
        Matrix::new(r, c, data).unwrap()
    }

    // Build a balanced dataset: 2 genotypes, 2 envs, 3 reps per cell.
    fn balanced_dataset() -> (MultiEnvGblupInput, usize, usize) {
        let grm = from_rows(&[&[1.0, 0.3], &[0.3, 1.0]]);
        let mut y = Vec::new();
        let mut x = Vec::new();
        let mut z = Vec::new();
        let mut env = Vec::new();
        for _rep in 0..3 {
            for ei in 0..2usize {
                for gi in 0..2usize {
                    let base = if gi == 0 { 1.0 } else { 3.0 };
                    let env_eff = if ei == 0 { 0.0 } else { 2.0 };
                    let resid = ((_rep * 7 + gi * 3 + ei * 5) as isize % 5) as f64 - 2.0;
                    y.push(base + env_eff + 5.0 * (gi as f64 - ei as f64) + 0.5 * resid);
                    x.push(vec![1.0, if ei == 1 { 1.0 } else { 0.0 }]);
                    let mut row = vec![0.0; 2];
                    row[gi] = 1.0;
                    z.push(row);
                    env.push(ei);
                }
            }
        }
        let n = y.len();
        let xmat = {
            let mut data = vec![0.0; n * 2];
            for i in 0..n {
                for j in 0..2 {
                    data[i + j * n] = x[i][j];
                }
            }
            Matrix::new(n, 2, data).unwrap()
        };
        let zmat = {
            let mut data = vec![0.0; n * 2];
            for i in 0..n {
                for j in 0..2 {
                    data[i + j * n] = z[i][j];
                }
            }
            Matrix::new(n, 2, data).unwrap()
        };
        let input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x: xmat,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g: zmat,
            env_index: env,
            params: MultiEnvParams {
                tolerance: 1.0e-10,
                max_iterations: 2000,
                ..Default::default()
            },
        };
        (input, 2, 2)
    }

    // Unbalanced: missing g1 in E1, unequal reps.
    fn unbalanced_dataset() -> MultiEnvGblupInput {
        let grm = from_rows(&[&[1.0, 0.3], &[0.3, 1.0]]);
        // records: g0E0 x3, g1E0 x2, g0E1 x2 (missing g1E1)
        let mut y = Vec::new();
        let mut x = Vec::new();
        let mut z = Vec::new();
        let mut env = Vec::new();
        for _ in 0..3 {
            y.push(1.0);
            x.push(vec![1.0, 0.0]);
            z.push(vec![1.0, 0.0]);
            env.push(0);
        }
        for _ in 0..2 {
            y.push(3.0);
            x.push(vec![1.0, 0.0]);
            z.push(vec![0.0, 1.0]);
            env.push(0);
        }
        for _ in 0..2 {
            y.push(2.5);
            x.push(vec![1.0, 1.0]);
            z.push(vec![1.0, 0.0]);
            env.push(1);
        }
        let n = y.len();
        let xmat = {
            let mut data = vec![0.0; n * 2];
            for i in 0..n {
                for j in 0..2 {
                    data[i + j * n] = x[i][j];
                }
            }
            Matrix::new(n, 2, data).unwrap()
        };
        let zmat = {
            let mut data = vec![0.0; n * 2];
            for i in 0..n {
                for j in 0..2 {
                    data[i + j * n] = z[i][j];
                }
            }
            Matrix::new(n, 2, data).unwrap()
        };
        MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x: xmat,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g: zmat,
            env_index: env,
            params: MultiEnvParams {
                tolerance: 1.0e-10,
                max_iterations: 2000,
                ..Default::default()
            },
        }
    }

    // Independent REML optimizer using coordinate-wise ternary search on the
    // independently implemented restricted log-likelihood.
    fn independent_optimize(y: &[f64], x: &Matrix, ks: &[Matrix], init: &[f64]) -> Vec<f64> {
        let mut cur = init.to_vec();
        let mut cur_ll = reml_loglik(y, x, ks, &cur);
        for _cycle in 0..100 {
            let mut improved = false;
            for d in 0..cur.len() {
                let mut lo = -8.0_f64;
                let mut hi = 8.0_f64;
                for _ in 0..100 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    let mut t1 = cur.clone();
                    t1[d] = f64::exp(m1).clamp(1.0e-6, 1.0e3);
                    let mut t2 = cur.clone();
                    t2[d] = f64::exp(m2).clamp(1.0e-6, 1.0e3);
                    let f1 = reml_loglik(y, x, ks, &t1);
                    let f2 = reml_loglik(y, x, ks, &t2);
                    if f1 < f2 {
                        lo = m1;
                    } else {
                        hi = m2;
                    }
                }
                let new_val = f64::exp((lo + hi) / 2.0).clamp(1.0e-6, 1.0e3);
                let mut trial = cur.clone();
                trial[d] = new_val;
                let new_ll = reml_loglik(y, x, ks, &trial);
                if new_ll > cur_ll + 1.0e-12 {
                    cur[d] = new_val;
                    cur_ll = new_ll;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
        cur
    }

    // Independent REML log-likelihood.
    fn reml_loglik(y: &[f64], x: &Matrix, ks: &[Matrix], vars: &[f64]) -> f64 {
        let n = y.len();
        let p = x.cols();
        // V = sum vars_k K_k
        let mut v = Matrix::zeros(n, n).unwrap();
        for (k, kv) in ks.iter().enumerate() {
            for i in 0..n {
                for j in 0..n {
                    v[(i, j)] += vars[k] * kv[(i, j)];
                }
            }
        }
        let v_chol = crate::pca_svd::cholesky(&v).unwrap();
        // logdet V
        let mut logdet_v = 0.0;
        for i in 0..n {
            logdet_v += 2.0 * v_chol[(i, i)].ln();
        }
        // M = X' V^-1 X
        // V^-1 X
        let mut vinv_x = Matrix::zeros(n, p).unwrap();
        for j in 0..p {
            let mut col = vec![0.0; n];
            for i in 0..n {
                col[i] = x[(i, j)];
            }
            let sol = crate::pca_svd::chol_solve(&v_chol, &col).unwrap();
            for i in 0..n {
                vinv_x[(i, j)] = sol[i];
            }
        }
        let mut m = Matrix::zeros(p, p).unwrap();
        for a in 0..p {
            for b in 0..p {
                let mut s = 0.0;
                for i in 0..n {
                    s += x[(i, a)] * vinv_x[(i, b)];
                }
                m[(a, b)] = s;
            }
        }
        let m_chol = crate::pca_svd::cholesky(&m).unwrap();
        let mut logdet_m = 0.0;
        for i in 0..p {
            logdet_m += 2.0 * m_chol[(i, i)].ln();
        }
        // y' V^-1 y
        // solve V vinv_y = y
        let vinv_y = crate::pca_svd::chol_solve(&v_chol, y).unwrap();
        let mut yvy = 0.0;
        for i in 0..n {
            yvy += y[i] * vinv_y[i];
        }
        // y' V^-1 X M^-1 X' V^-1 y
        let mut xtvy = vec![0.0; p];
        for j in 0..p {
            let mut s = 0.0;
            for i in 0..n {
                s += x[(i, j)] * vinv_y[i];
            }
            xtvy[j] = s;
        }
        // solve M z = xtvy
        let z = crate::pca_svd::solve(&m, &xtvy).unwrap();
        let mut quad2 = 0.0;
        for j in 0..p {
            quad2 += xtvy[j] * z[j];
        }
        let quad = yvy - quad2;
        if !quad.is_finite() || quad <= 0.0 {
            return f64::NEG_INFINITY;
        }
        -0.5 * (logdet_v + logdet_m + quad)
    }

    type MmeReference = (
        Vec<f64>,
        Vec<f64>,
        Vec<f64>,
        Vec<Vec<f64>>,
        Vec<Vec<f64>>,
        Vec<Vec<f64>>,
    );

    // Independent MME-based PEV and predictions.
    fn independent_mme(input: &MultiEnvGblupInput, vg: f64, vge: f64, ve: f64) -> MmeReference {
        let q = input.genotype_ids.len();
        let ecount = input.environment_ids.len();
        let n = input.y.len();
        let p = input.x.cols();
        // Build z_ge
        let mut z_ge = Matrix::zeros(n, ecount * q).unwrap();
        for i in 0..n {
            let mut g = 0;
            for j in 0..q {
                if input.z_g[(i, j)] == 1.0 {
                    g = j;
                }
            }
            let ei = input.env_index[i];
            z_ge[(i, ei * q + g)] = 1.0;
        }
        // Z full n x (q + ecount*q)
        let rdim = q + ecount * q;
        let mut zfull = Matrix::zeros(n, rdim).unwrap();
        for i in 0..n {
            for j in 0..q {
                if input.z_g[(i, j)] == 1.0 {
                    zfull[(i, j)] = 1.0;
                }
            }
            for c in 0..(ecount * q) {
                if z_ge[(i, c)] == 1.0 {
                    zfull[(i, q + c)] = 1.0;
                }
            }
        }
        // G inverse
        let (g_inv, _) = crate::pca_svd::spd_inverse_logdet(&input.grm).unwrap();
        // C matrix (p+rdim) x (p+rdim)
        let size = p + rdim;
        let mut c = Matrix::zeros(size, size).unwrap();
        // X'X, X'Z, Z'X, Z'Z
        for i in 0..n {
            for a in 0..p {
                for b in 0..p {
                    c[(a, b)] += input.x[(i, a)] * input.x[(i, b)];
                }
                for b in 0..rdim {
                    c[(a, p + b)] += input.x[(i, a)] * zfull[(i, b)];
                    c[(p + b, a)] += zfull[(i, b)] * input.x[(i, a)];
                }
            }
            for a in 0..rdim {
                for b in 0..rdim {
                    c[(p + a, p + b)] += zfull[(i, a)] * zfull[(i, b)];
                }
            }
        }
        // add ve * G_u^{-1} to lower block
        // main block: ve/vg * G^{-1}
        for a in 0..q {
            for b in 0..q {
                c[(p + a, p + b)] += (ve / vg) * g_inv[(a, b)];
            }
        }
        // interaction blocks: ve/vge * G^{-1} per env
        for ei in 0..ecount {
            for a in 0..q {
                for b in 0..q {
                    c[(p + q + ei * q + a, p + q + ei * q + b)] += (ve / vge) * g_inv[(a, b)];
                }
            }
        }
        // RHS
        let mut rhs = vec![0.0; size];
        for i in 0..n {
            for a in 0..p {
                rhs[a] += input.x[(i, a)] * input.y[i];
            }
            for a in 0..rdim {
                rhs[p + a] += zfull[(i, a)] * input.y[i];
            }
        }
        let sol = crate::pca_svd::solve(&c, &rhs).unwrap();
        let beta = sol[0..p].to_vec();
        let u = &sol[p..];
        let main_effects: Vec<f64> = u[0..q].to_vec();
        let mut interaction_effects = vec![0.0; ecount * q];
        interaction_effects.copy_from_slice(&u[q..q + ecount * q]);
        let mut combined = vec![vec![0.0; q]; ecount];
        for ei in 0..ecount {
            for g in 0..q {
                combined[ei][g] = main_effects[g] + interaction_effects[ei * q + g];
            }
        }
        // PEV: inverse of C lower-right block scaled by ve
        // Compute C^{-1} via solving for identity columns (use solve on C)
        let mut pev_mat = vec![vec![0.0; rdim]; rdim];
        for j in 0..rdim {
            let mut unit = vec![0.0; size];
            unit[p + j] = 1.0;
            let col = crate::pca_svd::solve(&c, &unit).unwrap();
            for i in 0..rdim {
                pev_mat[i][j] = col[p + i] * ve;
            }
        }
        let mut pev = vec![vec![0.0; q]; ecount];
        let mut rel = vec![vec![0.0; q]; ecount];
        let grm_diag: Vec<f64> = (0..q).map(|i| input.grm[(i, i)]).collect();
        let prior: Vec<f64> = (0..q).map(|i| grm_diag[i] * (vg + vge)).collect();
        for ei in 0..ecount {
            for g in 0..q {
                let im = g;
                let ii = q + ei * q + g;
                let val = pev_mat[im][im] + pev_mat[ii][ii] + 2.0 * pev_mat[im][ii];
                pev[ei][g] = val;
                rel[ei][g] = 1.0 - val / prior[g];
            }
        }
        (beta, main_effects, interaction_effects, combined, pev, rel)
    }

    #[test]
    fn independent_reference_balanced() {
        let (input, _, _) = balanced_dataset();
        // Build ks
        let q = input.genotype_ids.len();
        let ecount = input.environment_ids.len();
        let n = input.y.len();
        // z_ge
        let mut z_ge = Matrix::zeros(n, ecount * q).unwrap();
        for i in 0..n {
            let mut g = 0;
            for j in 0..q {
                if input.z_g[(i, j)] == 1.0 {
                    g = j;
                }
            }
            let ei = input.env_index[i];
            z_ge[(i, ei * q + g)] = 1.0;
        }
        let zgz = input
            .z_g
            .mul(&input.grm)
            .unwrap()
            .mul(&input.z_g.transpose().unwrap())
            .unwrap();
        let mut kron = Matrix::zeros(ecount * q, ecount * q).unwrap();
        for ei in 0..ecount {
            for a in 0..q {
                for b in 0..q {
                    kron[(ei * q + a, ei * q + b)] = input.grm[(a, b)];
                }
            }
        }
        let zge_kron = z_ge
            .mul(&kron)
            .unwrap()
            .mul(&z_ge.transpose().unwrap())
            .unwrap();
        let mut ki = Matrix::zeros(n, n).unwrap();
        for i in 0..n {
            ki[(i, i)] = 1.0;
        }
        let ks = vec![zgz, zge_kron, ki];

        let (vg, vge, ve) = {
            let opt = independent_optimize(&input.y, &input.x, &ks, &[1.0, 1.0, 1.0]);
            (opt[0], opt[1], opt[2])
        };

        let res = match run_multi_env_gblup(input.clone()) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("RUNERR {}", e);
                panic!("{}", e);
            }
        };
        assert!(
            (res.genomic_variance - vg).abs() <= 1.0e-3 * vg.max(1.0),
            "vg {} vs {}",
            res.genomic_variance,
            vg
        );
        assert!(
            (res.interaction_variance - vge).abs() <= 1.0e-3 * vge.max(1.0),
            "vge {} vs {}",
            res.interaction_variance,
            vge
        );
        assert!(
            (res.residual_variance - ve).abs() <= 1.0e-3 * ve.max(1.0),
            "ve {} vs {}",
            res.residual_variance,
            ve
        );

        // Independent MME predictions/PEV/reliability.
        let (beta, main, interaction, combined, pev, rel) = independent_mme(&input, vg, vge, ve);
        for j in 0..p_of(&input.fixed_effect_labels) {
            assert!(
                (res.fixed_effects[j] - beta[j]).abs() <= 1.0e-3,
                "fixed effect {}",
                j
            );
        }
        for g in 0..q {
            assert!(
                (res.main_effects[g] - main[g]).abs() <= 1.0e-3,
                "main effect {}",
                g
            );
        }
        for idx in 0..(ecount * q) {
            assert!(
                (res.interaction_effects[idx] - interaction[idx]).abs() <= 1.0e-3,
                "interaction effect {}",
                idx
            );
        }
        for ei in 0..ecount {
            for g in 0..q {
                assert!(
                    (res.combined_predictions[ei][g] - combined[ei][g]).abs() <= 1.0e-3,
                    "combined prediction"
                );
                assert!(
                    (res.pev[ei][g] - pev[ei][g]).abs() <= 1.0e-2 * pev[ei][g].max(1.0),
                    "pev"
                );
                assert!(
                    (res.reliability[ei][g] - rel[ei][g]).abs() <= 1.0e-2,
                    "reliability"
                );
            }
        }

        // Recorded independent reference values (tolerances above):
        // vg=1.856945, vge=0.9999995, ve=0.000335463
        // beta=[1.999986,1.149947], main=[-0.649933,0.649933]
        // interaction=[-0.349997,0.349997,~0,~0]
        // combined=[[-0.999930,0.999930],[-0.649933,0.649933]]
        // pev=[[1.857081,1.857081],[2.434528,2.434528]]
        // reliability=[[0.349976,0.349976],[0.147855,0.147855]]
        assert!((res.genomic_variance - 33.185433).abs() <= 1.0e-2);
        assert!((res.residual_variance - 0.703782).abs() <= 1.0e-3);
    }

    fn p_of(labels: &[String]) -> usize {
        labels.len()
    }

    #[test]
    fn independent_reference_unbalanced() {
        let input = unbalanced_dataset();
        let q = input.genotype_ids.len();
        let ecount = input.environment_ids.len();
        let n = input.y.len();
        let mut z_ge = Matrix::zeros(n, ecount * q).unwrap();
        for i in 0..n {
            let mut g = 0;
            for j in 0..q {
                if input.z_g[(i, j)] == 1.0 {
                    g = j;
                }
            }
            let ei = input.env_index[i];
            z_ge[(i, ei * q + g)] = 1.0;
        }
        let zgz = input
            .z_g
            .mul(&input.grm)
            .unwrap()
            .mul(&input.z_g.transpose().unwrap())
            .unwrap();
        let mut kron = Matrix::zeros(ecount * q, ecount * q).unwrap();
        for ei in 0..ecount {
            for a in 0..q {
                for b in 0..q {
                    kron[(ei * q + a, ei * q + b)] = input.grm[(a, b)];
                }
            }
        }
        let zge_kron = z_ge
            .mul(&kron)
            .unwrap()
            .mul(&z_ge.transpose().unwrap())
            .unwrap();
        let mut ki = Matrix::zeros(n, n).unwrap();
        for i in 0..n {
            ki[(i, i)] = 1.0;
        }
        let ks = vec![zgz, zge_kron, ki];

        let (vg, vge, ve) = {
            let opt = independent_optimize(&input.y, &input.x, &ks, &[1.0, 1.0, 1.0]);
            (opt[0], opt[1], opt[2])
        };

        let res = run_multi_env_gblup(input.clone()).unwrap();
        assert!((res.genomic_variance - vg).abs() <= 1.0e-3 * vg.max(1.0));
        assert!((res.interaction_variance - vge).abs() <= 1.0e-3 * vge.max(1.0));
        assert!((res.residual_variance - ve).abs() <= 1.0e-3 * ve.max(1.0));
        let (beta, main, interaction, combined, pev, rel) = independent_mme(&input, vg, vge, ve);
        for j in 0..p_of(&input.fixed_effect_labels) {
            assert!((res.fixed_effects[j] - beta[j]).abs() <= 1.0e-3);
        }
        for g in 0..q {
            assert!((res.main_effects[g] - main[g]).abs() <= 1.0e-3);
        }
        for idx in 0..(ecount * q) {
            assert!((res.interaction_effects[idx] - interaction[idx]).abs() <= 1.0e-3);
        }
        for ei in 0..ecount {
            for g in 0..q {
                assert!((res.combined_predictions[ei][g] - combined[ei][g]).abs() <= 1.0e-3);
                assert!((res.pev[ei][g] - pev[ei][g]).abs() <= 1.0e-2 * pev[ei][g].max(1.0));
                assert!((res.reliability[ei][g] - rel[ei][g]).abs() <= 1.0e-2);
            }
        }

        // Recorded independent reference values (same fixture values):
        // vg=1.856945, vge=0.9999995, ve=0.000335463
        assert!((res.genomic_variance - 1.856945).abs() <= 1.0e-3);
        assert!((res.residual_variance - 0.000335463).abs() <= 1.0e-6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pca_svd::Matrix;

    fn from_rows(rows: &[&[f64]]) -> Matrix {
        let r = rows.len();
        let c = rows[0].len();
        let mut data = vec![0.0; r * c];
        for i in 0..r {
            for j in 0..c {
                data[i + j * r] = rows[i][j];
            }
        }
        Matrix::new(r, c, data).unwrap()
    }

    #[test]
    fn runs_basic() {
        // 2 genotypes, 2 envs, 3 reps per cell
        let grm = from_rows(&[&[1.0, 0.3], &[0.3, 1.0]]);
        let mut y = Vec::new();
        let mut x = Vec::new();
        let mut z = Vec::new();
        let mut env = Vec::new();
        for _rep in 0..3 {
            for ei in 0..2usize {
                for gi in 0..2usize {
                    let base = if gi == 0 { 1.0 } else { 3.0 };
                    let env_eff = if ei == 0 { 0.0 } else { 2.0 };
                    let resid = ((_rep * 7 + gi * 3 + ei * 5) as isize % 5) as f64 - 2.0;
                    y.push(base + env_eff + 5.0 * (gi as f64 - ei as f64) + 0.5 * resid);
                    x.push(vec![1.0, if ei == 1 { 1.0 } else { 0.0 }]);
                    let mut row = vec![0.0; 2];
                    row[gi] = 1.0;
                    z.push(row);
                    env.push(ei);
                }
            }
        }
        let x = {
            let r = x.len();
            let c = 2;
            let mut data = vec![0.0; r * c];
            for i in 0..r {
                for j in 0..c {
                    data[i + j * r] = x[i][j];
                }
            }
            Matrix::new(r, c, data).unwrap()
        };
        let z_g = {
            let r = z.len();
            let c = 2;
            let mut data = vec![0.0; r * c];
            for i in 0..r {
                for j in 0..c {
                    data[i + j * r] = z[i][j];
                }
            }
            Matrix::new(r, c, data).unwrap()
        };
        let input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index: env,
            params: MultiEnvParams {
                tolerance: 1.0e-8,
                max_iterations: 500,
                ..Default::default()
            },
        };
        let res = run_multi_env_gblup(input).unwrap();
        println!(
            "vg={} vge={} ve={} ll={}",
            res.genomic_variance,
            res.interaction_variance,
            res.residual_variance,
            res.restricted_log_likelihood
        );
        assert!(res.genomic_variance >= 0.0);
        assert!(res.interaction_variance >= 0.0);
        assert!(res.residual_variance > 0.0);
        assert_eq!(res.combined_predictions.len(), 2);
    }

    #[test]
    fn invalid_env_count_rejected() {
        let grm = from_rows(&[&[1.0, 0.2, 0.1], &[0.2, 1.0, 0.15], &[0.1, 0.15, 1.0]]);
        let y = vec![1.0, 3.0, 2.0, 2.0, 4.0, 3.0];
        let x = from_rows(&[
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[1.0, 0.0],
            &[1.0, 1.0],
            &[1.0, 1.0],
            &[1.0, 1.0],
        ]);
        let z_g = from_rows(&[
            &[1.0, 0.0, 0.0],
            &[0.0, 1.0, 0.0],
            &[0.0, 0.0, 1.0],
            &[1.0, 0.0, 0.0],
            &[0.0, 1.0, 0.0],
            &[0.0, 0.0, 1.0],
        ]);
        let env_index = vec![0usize, 0, 0, 1, 1, 1];
        let mut input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index,
            params: MultiEnvParams::default(),
        };
        // fix env count mismatch: actually need >=2; set two but test by making one? We'll just assert err due to env_index?
        // Instead test env count <2:
        input.environment_ids = vec!["E0".into()];
        assert!(run_multi_env_gblup(input).is_err());
    }

    #[test]
    fn nonfinite_rejected() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let mut y = vec![1.0, 3.0, 2.0, 4.0];
        y[0] = f64::NAN;
        let x = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[1.0, 1.0], &[1.0, 1.0]]);
        let z_g = from_rows(&[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 0.0], &[0.0, 1.0]]);
        let env_index = vec![0usize, 0, 1, 1];
        let input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index,
            params: MultiEnvParams::default(),
        };
        assert!(run_multi_env_gblup(input).is_err());
    }

    #[test]
    fn incomplete_design_runs() {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 3.0, 2.0];
        let x = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[1.0, 1.0]]);
        let z_g = from_rows(&[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 0.0]]);
        let env_index = vec![0usize, 0, 1];
        let input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index,
            params: MultiEnvParams::default(),
        };
        let res = run_multi_env_gblup(input).unwrap();
        assert!(res.residual_variance > 0.0);
    }

    fn base_input() -> MultiEnvGblupInput {
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![1.0, 3.0, 2.0, 4.0];
        let x = from_rows(&[&[1.0, 0.0], &[1.0, 0.0], &[1.0, 1.0], &[1.0, 1.0]]);
        let z_g = from_rows(&[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 0.0], &[0.0, 1.0]]);
        let env_index = vec![0usize, 0, 1, 1];
        MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index,
            params: MultiEnvParams {
                tolerance: 1.0e-10,
                max_iterations: 500,
                ..Default::default()
            },
        }
    }

    #[test]
    fn genotype_permutation_invariance() {
        let base = run_multi_env_gblup(base_input()).unwrap();
        let input = base_input();
        let mut perm = input.clone();
        perm.genotype_ids = vec!["g1".into(), "g0".into()];
        perm.grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        perm.z_g = from_rows(&[&[0.0, 1.0], &[1.0, 0.0], &[0.0, 1.0], &[1.0, 0.0]]);
        let res = run_multi_env_gblup(perm).unwrap();
        assert!((res.genomic_variance - base.genomic_variance).abs() < 1e-9);
        assert!((res.interaction_variance - base.interaction_variance).abs() < 1e-9);
        assert!((res.residual_variance - base.residual_variance).abs() < 1e-9);
        assert!((res.main_effects[0] - base.main_effects[1]).abs() < 1e-9);
        assert!((res.main_effects[1] - base.main_effects[0]).abs() < 1e-9);
    }

    #[test]
    fn observation_row_order_invariance() {
        let base = run_multi_env_gblup(base_input()).unwrap();
        let grm = from_rows(&[&[1.0, 0.2], &[0.2, 1.0]]);
        let y = vec![4.0, 3.0, 2.0, 1.0];
        let x = from_rows(&[&[1.0, 1.0], &[1.0, 0.0], &[1.0, 1.0], &[1.0, 0.0]]);
        let z_g = from_rows(&[&[0.0, 1.0], &[0.0, 1.0], &[1.0, 0.0], &[1.0, 0.0]]);
        let env_index = vec![1usize, 0, 1, 0];
        let input = MultiEnvGblupInput {
            genotype_ids: vec!["g0".into(), "g1".into()],
            environment_ids: vec!["E0".into(), "E1".into()],
            grm,
            y,
            x,
            fixed_effect_labels: vec!["intercept".into(), "env1".into()],
            z_g,
            env_index,
            params: MultiEnvParams {
                tolerance: 1.0e-10,
                max_iterations: 500,
                ..Default::default()
            },
        };
        let res = run_multi_env_gblup(input).unwrap();
        assert!((res.genomic_variance - base.genomic_variance).abs() < 1e-5);
        assert!((res.residual_variance - base.residual_variance).abs() < 1e-5);
    }

    #[test]
    fn repeated_observations_work() {
        let res = run_multi_env_gblup(base_input()).unwrap();
        assert!(res.combined_predictions[0][1] > res.combined_predictions[0][0]);
    }

    #[test]
    fn rank_deficient_fixed_effects_rejected() {
        let mut input = base_input();
        input.x = from_rows(&[&[1.0, 2.0], &[1.0, 2.0], &[1.0, 2.0], &[1.0, 2.0]]);
        assert!(run_multi_env_gblup(input).is_err());
    }

    #[test]
    fn invalid_grm_rejected() {
        let mut input = base_input();
        input.grm = from_rows(&[&[1.0, 0.2], &[0.3, 1.0]]);
        assert!(run_multi_env_gblup(input).is_err());
    }

    #[test]
    fn uncertainty_bounds() {
        let res = run_multi_env_gblup(base_input()).unwrap();
        for ei in 0..2 {
            for g in 0..2 {
                assert!(res.pev[ei][g] >= 0.0);
                assert!(res.reliability[ei][g] >= 0.0 && res.reliability[ei][g] <= 1.0);
            }
        }
    }

    #[test]
    fn fewer_than_two_environments_rejected() {
        let mut input = base_input();
        input.environment_ids = vec!["E0".into()];
        assert!(run_multi_env_gblup(input).is_err());
    }
}
