"""
Breeding Value Estimation Service
BLUP, GBLUP, and genomic prediction methods
"""

import math
from datetime import datetime
from typing import Any
from uuid import uuid4


class BreedingValueService:
    """Service for breeding value estimation and genomic prediction"""

    def __init__(self):
        # In-memory storage
        self.analyses: dict[str, dict] = {}
        self.breeding_values: dict[str, list[dict]] = {}

    def estimate_blup(
        self,
        phenotypes: list[dict[str, Any]],
        pedigree: list[dict[str, str]] | None = None,
        fixed_effects: list[str] | None = None,
        trait: str = "value",
        heritability: float = 0.3,
    ) -> dict:
        """
        Estimate breeding values using BLUP (Best Linear Unbiased Prediction)
        Simplified implementation using Henderson's mixed model equations
        """
        n = len(phenotypes)
        if n < 3:
            return {"error": "Need at least 3 observations"}

        # Extract values
        ids = [p.get("id", f"IND-{i}") for i, p in enumerate(phenotypes)]
        values = [p[trait] for p in phenotypes]

        # Calculate overall mean
        overall_mean = sum(values) / n

        # Calculate variance components
        variance = sum((v - overall_mean) ** 2 for v in values) / (n - 1)
        genetic_variance = heritability * variance
        residual_variance = (1 - heritability) * variance

        # Simplified BLUP: EBV = h² × (phenotype - mean)
        # This is a simplified version; full BLUP requires matrix operations
        lambda_val = residual_variance / genetic_variance if genetic_variance > 0 else 1

        breeding_values = []
        for i, (ind_id, value) in enumerate(zip(ids, values, strict=False)):
            deviation = value - overall_mean
            ebv = heritability * deviation
            reliability = heritability / (1 + lambda_val)  # Simplified reliability

            breeding_values.append(
                {
                    "individual_id": ind_id,
                    "phenotype": value,
                    "deviation": round(deviation, 4),
                    "ebv": round(ebv, 4),
                    "reliability": round(reliability, 4),
                }
            )

        # Sort by EBV
        breeding_values.sort(key=lambda x: x["ebv"], reverse=True)

        # Add rank
        for i, bv in enumerate(breeding_values):
            bv["rank"] = i + 1

        # Store analysis
        analysis_id = str(uuid4())
        analysis = {
            "analysis_id": analysis_id,
            "method": "BLUP (Heuristic Approximation)",
            "method_note": "Simplified calculation. For rigorous analysis use Compute Engine.",
            "trait": trait,
            "n_individuals": n,
            "heritability": heritability,
            "overall_mean": round(overall_mean, 4),
            "genetic_variance": round(genetic_variance, 4),
            "residual_variance": round(residual_variance, 4),
            "breeding_values": breeding_values,
            "top_10": breeding_values[:10],
            "created_at": datetime.now().isoformat(),
        }

        self.analyses[analysis_id] = analysis

        return analysis

    def estimate_gblup(
        self,
        phenotypes: list[dict[str, Any]],
        markers: list[dict[str, Any]],
        trait: str = "value",
        heritability: float = 0.3,
    ) -> dict:
        """
        Estimate genomic breeding values using GBLUP
        Uses genomic relationship matrix (G-matrix)
        """
        n = len(phenotypes)
        if n < 3:
            return {"error": "Need at least 3 observations"}

        if len(markers) != n:
            return {"error": "Number of marker records must match phenotypes"}

        # Extract values
        ids = [p.get("id", f"IND-{i}") for i, p in enumerate(phenotypes)]
        values = [p[trait] for p in phenotypes]

        # Calculate overall mean
        overall_mean = sum(values) / n

        # Calculate G-matrix (simplified - using marker similarity)
        # In practice, this would use VanRaden's method
        g_matrix = self._calculate_g_matrix(markers)

        # Calculate variance components
        variance = sum((v - overall_mean) ** 2 for v in values) / (n - 1)
        genetic_variance = heritability * variance
        residual_variance = (1 - heritability) * variance

        # Simplified GBLUP: GEBV = h² × G × (phenotype - mean) / diag(G)
        breeding_values = []
        for i, (ind_id, value) in enumerate(zip(ids, values, strict=False)):
            deviation = value - overall_mean

            # Weight by genomic relationship
            g_weight = g_matrix[i][i] if g_matrix else 1
            gebv = heritability * deviation * g_weight

            # Reliability based on genomic information
            reliability = heritability * g_weight

            breeding_values.append(
                {
                    "individual_id": ind_id,
                    "phenotype": value,
                    "deviation": round(deviation, 4),
                    "gebv": round(gebv, 4),
                    "reliability": round(min(reliability, 0.99), 4),
                    "g_diagonal": round(g_weight, 4),
                }
            )

        # Sort by GEBV
        breeding_values.sort(key=lambda x: x["gebv"], reverse=True)

        for i, bv in enumerate(breeding_values):
            bv["rank"] = i + 1

        analysis_id = str(uuid4())
        analysis = {
            "analysis_id": analysis_id,
            "method": "GBLUP (Heuristic Approximation)",
            "method_note": "Simplified calculation. For rigorous analysis use Compute Engine.",
            "trait": trait,
            "n_individuals": n,
            "n_markers": len(markers[0].get("genotypes", [])) if markers else 0,
            "heritability": heritability,
            "overall_mean": round(overall_mean, 4),
            "genetic_variance": round(genetic_variance, 4),
            "residual_variance": round(residual_variance, 4),
            "breeding_values": breeding_values,
            "top_10": breeding_values[:10],
            "created_at": datetime.now().isoformat(),
        }

        self.analyses[analysis_id] = analysis

        return analysis

    def _calculate_g_matrix(self, markers: list[dict[str, Any]]) -> list[list[float]]:
        """
        Calculate genomic relationship matrix (G-matrix) using VanRaden Method 1.
        Delegates to the statistics.kinship service.
        """
        try:
            import numpy as np

            from app.modules.genomics.compute.statistics.kinship import calculate_vanraden_kinship

            # Convert markers dict to matrix M (n_ind x n_markers)
            # markers is list of dicts: [{'id': 'G1', 'genotypes': [0, 1, 2...]}, ...]

            # Extract genotype vectors
            genotype_vectors = [m.get("genotypes", []) for m in markers]

            # Validate dimensions
            if not genotype_vectors:
                return []

            n_markers = len(genotype_vectors[0])
            if any(len(v) != n_markers for v in genotype_vectors):
                # Fallback if inconsistent lengths
                return self._calculate_g_matrix_heuristic(markers)

            # Create numpy matrix
            M = np.array(genotype_vectors)

            # Calculate Kinship
            result = calculate_vanraden_kinship(M)

            if result.get("success"):
                return result["K"]  # Already list of lists
            else:
                return self._calculate_g_matrix_heuristic(markers)

        except ImportError:
            # Fallback if numpy/service not available
            return self._calculate_g_matrix_heuristic(markers)
        except Exception as e:
            print(f"G-Matrix calculation error: {e}")
            return self._calculate_g_matrix_heuristic(markers)

    def _calculate_g_matrix_heuristic(self, markers: list[dict[str, Any]]) -> list[list[float]]:
        """Fallback heuristic G-matrix calculation"""
        n = len(markers)
        g_matrix = [[0.0] * n for _ in range(n)]

        for i in range(n):
            for j in range(i, n):
                geno_i = markers[i].get("genotypes", [])
                geno_j = markers[j].get("genotypes", [])

                if geno_i and geno_j and len(geno_i) == len(geno_j):
                    matches = sum(1 for a, b in zip(geno_i, geno_j, strict=False) if a == b)
                    similarity = matches / len(geno_i)
                else:
                    similarity = 1.0 if i == j else 0.5

                g_matrix[i][j] = similarity
                g_matrix[j][i] = similarity

        return g_matrix

    def predict_cross(
        self,
        parent1_ebv: float,
        parent2_ebv: float,
        trait_mean: float,
        heritability: float = 0.3,
    ) -> dict:
        """
        Predict offspring performance from cross
        """
        # Mid-parent value
        mid_parent = (parent1_ebv + parent2_ebv) / 2

        # Predicted offspring EBV
        offspring_ebv = mid_parent

        # Predicted phenotype
        predicted_phenotype = trait_mean + offspring_ebv

        # Mendelian sampling variance
        mendelian_variance = 0.5 * heritability * (1 - heritability)

        return {
            "parent1_ebv": parent1_ebv,
            "parent2_ebv": parent2_ebv,
            "mid_parent_value": round(mid_parent, 4),
            "offspring_ebv": round(offspring_ebv, 4),
            "predicted_phenotype": round(predicted_phenotype, 4),
            "mendelian_sampling_sd": round(math.sqrt(mendelian_variance), 4),
            "prediction_range": {
                "low": round(predicted_phenotype - 2 * math.sqrt(mendelian_variance), 4),
                "high": round(predicted_phenotype + 2 * math.sqrt(mendelian_variance), 4),
            },
        }

    def calculate_accuracy(
        self,
        predicted: list[float],
        observed: list[float],
    ) -> dict:
        """Calculate prediction accuracy"""
        n = len(predicted)
        if n != len(observed) or n < 3:
            return {"error": "Need matching lists with at least 3 values"}

        # Correlation
        mean_pred = sum(predicted) / n
        mean_obs = sum(observed) / n

        numerator = sum(
            (p - mean_pred) * (o - mean_obs) for p, o in zip(predicted, observed, strict=False)
        )
        denom_pred = math.sqrt(sum((p - mean_pred) ** 2 for p in predicted))
        denom_obs = math.sqrt(sum((o - mean_obs) ** 2 for o in observed))

        correlation = numerator / (denom_pred * denom_obs) if denom_pred * denom_obs > 0 else 0

        # Mean squared error
        mse = sum((p - o) ** 2 for p, o in zip(predicted, observed, strict=False)) / n
        rmse = math.sqrt(mse)

        # Bias
        bias = sum(p - o for p, o in zip(predicted, observed, strict=False)) / n

        return {
            "n": n,
            "correlation": round(correlation, 4),
            "r_squared": round(correlation**2, 4),
            "mse": round(mse, 4),
            "rmse": round(rmse, 4),
            "bias": round(bias, 4),
        }

    def rank_candidates(
        self,
        breeding_values: list[dict[str, Any]],
        selection_intensity: float = 0.1,
        ebv_key: str = "ebv",
    ) -> dict:
        """Rank and select breeding candidates"""
        n = len(breeding_values)
        n_select = max(1, int(n * selection_intensity))

        # Sort by EBV
        sorted_bv = sorted(breeding_values, key=lambda x: x.get(ebv_key, 0), reverse=True)

        selected = sorted_bv[:n_select]

        # Calculate selection differential
        all_ebvs = [bv.get(ebv_key, 0) for bv in breeding_values]
        selected_ebvs = [bv.get(ebv_key, 0) for bv in selected]

        mean_all = sum(all_ebvs) / n if n > 0 else 0
        mean_selected = sum(selected_ebvs) / len(selected) if selected else 0

        return {
            "total_candidates": n,
            "n_selected": n_select,
            "selection_intensity": selection_intensity,
            "mean_ebv_all": round(mean_all, 4),
            "mean_ebv_selected": round(mean_selected, 4),
            "selection_differential": round(mean_selected - mean_all, 4),
            "selected": selected,
        }

    def get_analysis(self, analysis_id: str) -> dict | None:
        """Get analysis results"""
        return self.analyses.get(analysis_id)

    def list_analyses(self) -> list[dict]:
        """List all analyses"""
        return [
            {
                "analysis_id": a["analysis_id"],
                "method": a["method"],
                "trait": a["trait"],
                "n_individuals": a["n_individuals"],
                "created_at": a["created_at"],
            }
            for a in self.analyses.values()
        ]

    def get_methods(self) -> list[dict]:
        """Get available breeding value estimation methods"""
        return [
            {
                "code": "blup",
                "name": "BLUP",
                "description": "Best Linear Unbiased Prediction using pedigree",
                "requires": ["phenotypes", "pedigree (optional)"],
            },
            {
                "code": "gblup",
                "name": "GBLUP",
                "description": "Genomic BLUP using marker data",
                "requires": ["phenotypes", "markers"],
            },
            {
                "code": "ssblup",
                "name": "ssGBLUP",
                "description": "Single-step GBLUP (pedigree + genomic)",
                "requires": ["phenotypes", "pedigree", "markers"],
                "status": "planned",
            },
        ]

    def solve_mme(
        self,
        X: list[list[float]],
        Z: list[list[float]],
        y: list[float],
        R_inv: list[list[float]],
        G_inv: list[list[float]],
    ) -> dict[str, Any]:
        """
        Solve Mixed Model Equations (MME)
        Henderson's MME:
        [X'R-1X  X'R-1Z] [b] = [X'R-1y]
        [Z'R-1X  Z'R-1Z + G-1] [u] = [Z'R-1y]

        Args:
            X: Design matrix for fixed effects
            Z: Design matrix for random effects (genotypes)
            y: Vector of observations
            R_inv: Inverse of residual variance matrix (usually I * 1/var_e)
            G_inv: Inverse of genetic variance matrix (A-inverse * lambda)

        Returns:
            Dict containing fixed_effects (b) and random_effects (u - EBVs)
        """
        try:
            import numpy as np
            from scipy import linalg

            # Convert to numpy arrays
            X = np.array(X)
            Z = np.array(Z)
            y = np.array(y)
            R_inv = np.array(R_inv)
            G_inv = np.array(G_inv)

            # Left Hand Side (LHS) components
            Xt = X.T
            Zt = Z.T

            # X'R-1X
            XRX = Xt @ R_inv @ X

            # X'R-1Z
            XRZ = Xt @ R_inv @ Z

            # Z'R-1X
            ZRX = Zt @ R_inv @ X

            # Z'R-1Z + G-1
            ZRZ_G = (Zt @ R_inv @ Z) + G_inv

            # Construct LHS matrix
            # [[XRX, XRZ],
            #  [ZRX, ZRZ_G]]
            LHS_top = np.hstack((XRX, XRZ))
            LHS_bot = np.hstack((ZRX, ZRZ_G))
            LHS = np.vstack((LHS_top, LHS_bot))

            # Right Hand Side (RHS) components
            # [X'R-1y]
            # [Z'R-1y]
            XRy = Xt @ R_inv @ y
            ZRy = Zt @ R_inv @ y

            RHS = np.concatenate((XRy, ZRy))

            # Solve for [b, u]
            # LHS * sol = RHS  => sol = LHS-1 * RHS
            try:
                solution = linalg.solve(LHS, RHS)
            except np.linalg.LinAlgError:
                # Add small ridge if singular
                LHS_reg = LHS + np.eye(LHS.shape[0]) * 1e-6
                solution = linalg.solve(LHS_reg, RHS)

            # Split solution into b (fixed) and u (random)
            n_fixed = X.shape[1]
            b = solution[:n_fixed]
            u = solution[n_fixed:]

            return {
                "fixed_effects": b.tolist(),
                "random_effects": u.tolist(),  # These are the EBVs
                "success": True,
            }

        except ImportError:
            return {"error": "NumPy/SciPy not installed", "success": False}
        except Exception as e:
            return {"error": str(e), "success": False}

    async def get_breeding_values_from_db(
        self,
        db,  # AsyncSession
        study_db_ids: list[str],
        trait_db_id: str,
        *,
        tenant_id: str,
        actor_id: str,
        authorization: str | None = None,
        reml_client=None,  # RemlCellClient; built from settings when omitted (tests inject a fake)
        lineage_client=None,  # RustLineageClient; built from settings when omitted (tests inject a fake)
    ) -> dict[str, Any]:
        """
        Calculate Estimated Breeding Values (EBV) from Database using BLUP

        This fetches raw observations, constructs the design matrices (X and Z),
        estimates variance components via the compute cell's ``reml-ai`` method,
        and solves the Mixed Model Equations with the estimated variances.

        Pedigree parentage resolves through the Rust breeding authority
        (germplasm accession identity + breeding cross/progeny lineage);
        the legacy Python pedigree resolver is retired from this path.
        The numerical REML estimation terminates in ``platform/cells/compute``:
        this service owns observation retrieval, tenant filtering, and domain
        preparation only. A failed or refused estimation is returned as an
        explicit error; it is never replaced with an assumed heritability.
        """
        import numpy as np
        from sqlalchemy import Float, cast, select

        from app.models.core import Study
        from app.models.germplasm import Germplasm
        from app.models.phenotyping import Observation, ObservationUnit, ObservationVariable

        # 1. Fetch raw observations
        stmt = (
            select(
                Germplasm.germplasm_name,
                Study.study_name,
                cast(Observation.value, Float).label("value"),
            )
            .join(ObservationUnit, Observation.observation_unit_id == ObservationUnit.id)
            .join(Germplasm, Observation.germplasm_id == Germplasm.id)
            .join(Study, Observation.study_id == Study.id)
            .join(
                ObservationVariable, Observation.observation_variable_id == ObservationVariable.id
            )
            .where(ObservationVariable.observation_variable_db_id == trait_db_id)
            .where(Study.study_db_id.in_(study_db_ids))
        )

        result = await db.execute(stmt)
        rows = result.all()

        if not rows:
            return {"error": "No data found"}

        # 2. Prepare Data and Indices
        # Rows without a measured value carry no information: they are
        # excluded from the phenotype vector, the design matrices, AND the
        # factor levels (a level with zero observations would otherwise
        # create an all-zero design column the estimator must reject).
        valid_rows = [r for r in rows if r.value is not None]

        if not valid_rows:
            return {"error": "No data found"}

        # y: observations
        y = [float(r.value) for r in valid_rows]

        # Factors (levels drawn from observed rows only)
        genotypes = sorted({r.germplasm_name for r in valid_rows})
        environments = sorted({r.study_name for r in valid_rows})

        e_map = {e: i for i, e in enumerate(environments)}

        n_obs = len(y)
        n_geno = len(genotypes)
        n_env = len(environments)

        # 3. Construct the fixed-effect design matrix.
        # X: Fixed Effects (Environment) - One-hot encoding, observation
        # rows aligned. The random-effect design Z is built after pedigree
        # resolution: ancestor closure can grow the random-effect
        # population beyond the observed genotypes, and Z must span the
        # full expanded pedigree ordering (ancestors take zero columns —
        # no observations are fabricated for them).
        X = np.zeros((n_obs, n_env))

        for i, r in enumerate(valid_rows):
            # Fill X (Environment)
            env_idx = e_map[r.study_name]
            X[i, env_idx] = 1

        # 4. Pedigree relationship FIRST (or its explicit absence).
        # REML must estimate under the same relationship model BLUP
        # solves with, so the pedigree job is submitted before any
        # variance estimation: its shipped canonical A feeds reml-ai and
        # its shipped derived A^-1 feeds blup-mme — one authoritative
        # computation, consumed twice by value. Triples resolve from the
        # structured Cross links under the request's RLS tenant scope;
        # free-text pedigree columns are never parsed. With no parent
        # links the path records NO_PEDIGREE and continues under the
        # long-standing explicit unrelated-founder assumption (A = I) —
        # marked, never silent. A malformed pedigree or refused pedigree
        # job fails here; it never degrades to identity behind the
        # caller's back, and REML never runs without a resolved
        # relationship model.
        from app.modules.breeding.services.reml_cell_client import (
            MAX_REML_GROUPS,
            MAX_REML_OBSERVATIONS,
            RemlCellClient,
            RemlCellError,
            RemlCellRejectedError,
            RemlCellTransportError,
            build_blup_inputs,
            build_pedigree_inputs,
            build_reml_inputs,
        )

        client = reml_client
        if client is None:
            from app.core.config import settings

            client = RemlCellClient(
                base_url=settings.COMPUTE_CELL_GATEWAY_URL,
                tenant_id=tenant_id,
                actor_id=actor_id,
                timeout_s=settings.COMPUTE_CELL_TIMEOUT_SECONDS,
                authorization=authorization,
            )

        if not np.all(np.isfinite(y)):
            return {
                "error": "Observation values must be finite for variance estimation",
                "error_kind": "invalid",
            }
        if n_obs > MAX_REML_OBSERVATIONS:
            return {
                "error": (
                    f"Observation count {n_obs} exceeds the REML cell budget "
                    f"({MAX_REML_OBSERVATIONS}); narrow the study selection"
                ),
                "error_kind": "invalid",
            }
        if n_geno > MAX_REML_GROUPS:
            return {
                "error": (
                    f"Genotype count {n_geno} exceeds the REML cell budget "
                    f"({MAX_REML_GROUPS}); narrow the study selection"
                ),
                "error_kind": "invalid",
            }
        if n_obs <= n_env:
            return {
                "error": (
                    f"Insufficient observations ({n_obs}) for {n_env} fixed-effect "
                    "environment(s): REML needs more observations than fixed effects"
                ),
                "error_kind": "invalid",
            }
        var_p = float(np.var(y)) if len(y) > 1 else 0.0
        if not np.isfinite(var_p) or var_p <= 0:
            return {
                "error": (
                    "Phenotypes carry no variation: variance components are "
                    "unidentifiable from constant observations"
                ),
                "error_kind": "invalid",
            }

        # 4. Pedigree lineage from the Rust breeding authority (or its
        # explicit absence). The legacy Python resolver
        # (pedigree_lineage.py) is retired from this path: analysis
        # genotype names map to accession public ids through the germplasm
        # cell, and parentage triples resolve through the breeding cell's
        # owned cross/progeny records in canonical topological order.
        # Python performs no pedigree mathematics and no ordering here —
        # only the public-id-to-name mapping the observation-aligned
        # matrices need. With no Rust parentage the path records
        # NO_PEDIGREE and continues under the explicit unrelated-founder
        # assumption (A = I) — marked, never silent. Malformed or refused
        # lineage fails here; it never degrades to identity, and REML
        # never runs without a resolved relationship model.
        from app.modules.breeding.services.rust_lineage_client import (
            NO_PEDIGREE,
            PEDIGREE_AVAILABLE,
            RustLineageClient,
            RustLineageDeniedError,
            RustLineageError,
            RustLineageTransportError,
        )

        lineage = lineage_client
        if lineage is None:
            from app.core.config import settings

            lineage = RustLineageClient(
                breeding_base_url=settings.BREEDING_CELL_GATEWAY_URL,
                germplasm_base_url=settings.GERMPLASM_CELL_GATEWAY_URL,
                tenant_id=tenant_id,
                actor_id=actor_id,
                timeout_s=settings.RUST_CELL_TIMEOUT_SECONDS,
                authorization=authorization,
            )
        try:
            pedigree = await lineage.resolve_analysis_pedigree(genotypes)
        except RustLineageDeniedError as exc:
            if exc.status in (401, 403):
                return {
                    "error": (
                        "Rust lineage cell refused the caller: "
                        f"{exc.code} (tenant/authorization not admitted)"
                    ),
                    "error_kind": "cell_denied",
                }
            return {
                "error": f"Rust lineage cell unavailable for pedigree: {exc}",
                "error_kind": "cell_unavailable",
            }
        except RustLineageTransportError as exc:
            return {
                "error": f"Rust lineage cell unavailable for pedigree: {exc}",
                "error_kind": "cell_unavailable",
            }
        except RustLineageError as exc:
            return {"error": f"Invalid pedigree lineage: {exc}", "error_kind": "invalid"}

        pedigree_job_block: dict[str, Any] | None = None
        pedigree_refs: list[str] = []
        if pedigree.status == PEDIGREE_AVAILABLE:
            try:
                pedigree_inputs = build_pedigree_inputs(
                    list(pedigree.individuals),
                    list(pedigree.sires),
                    list(pedigree.dams),
                )
            except RemlCellError as exc:
                return {"error": str(exc), "error_kind": "invalid"}
            cross_ids = sorted({ref for ref in pedigree.cross_refs if ref})
            pedigree_assumptions = (
                "pedigree-relationship construction for the estimate-from-db "
                "breeding-value workflow; parentage resolved by the Rust "
                "breeding cell from owned actual-cross records with full "
                "ancestor closure "
                f"({len(cross_ids)} producing crosses: "
                f"{', '.join(cross_ids[:4])}"
                f"{', …' if len(cross_ids) > 4 else ''}); Henderson direct "
                "inverse over the expanded pedigree population of "
                f"{len(pedigree.individuals)} individuals in canonical "
                "topological order; unknown parents are base founders; "
                "ancestors without observations take zero design columns, "
                "never fabricated observations"
            )
            try:
                relationship = await client.submit_pedigree(
                    pedigree_inputs, assumptions=pedigree_assumptions
                )
            except RemlCellRejectedError as exc:
                if exc.status in (401, 403):
                    return {
                        "error": (
                            "Compute cell refused the pedigree caller: "
                            f"{exc.code} (tenant/authorization not admitted)"
                        ),
                        "error_kind": "cell_denied",
                    }
                return {
                    "error": f"Pedigree relationship computation failed: {exc.code}",
                    "error_kind": "estimation_failed",
                }
            except (RemlCellTransportError, RemlCellError) as exc:
                return {
                    "error": f"Compute cell unavailable for pedigree: {exc}",
                    "error_kind": "cell_unavailable",
                }
            if relationship.individuals != list(pedigree.individuals):
                return {
                    "error": "Pedigree job order disagrees with the submitted triples",
                    "error_kind": "cell_unavailable",
                }
            # Canonical expanded population: the pedigree job echoes the
            # submitted canonical order, so its matrices are consumed
            # directly — no permutation, no second ordering. The same
            # mapping aligns every downstream consumer (pedigree job,
            # REML, BLUP): position j is pedigree.individuals[j]
            # everywhere (expanded pedigree ordering <-> random-effect
            # column ordering <-> A/A^-1 ordering).
            topo_pos = {name: t for t, name in enumerate(pedigree.individuals)}
            n_topo = len(pedigree.individuals)
            missing = [g for g in genotypes if g not in topo_pos]
            if missing:
                return {
                    "error": "Pedigree population drops observed genotypes",
                    "error_kind": "cell_unavailable",
                }
            if n_topo > MAX_REML_GROUPS:
                return {
                    "error": (
                        f"Expanded pedigree population {n_topo} exceeds the "
                        f"cell budget ({MAX_REML_GROUPS}); narrow the study "
                        "selection"
                    ),
                    "error_kind": "invalid",
                }
            n_ancestors = n_topo - n_geno
            flat_inv = relationship.a_inverse
            flat_a = relationship.a_matrix
            a_inv_rows = [flat_inv[t * n_topo : (t + 1) * n_topo] for t in range(n_topo)]
            a_rows = [flat_a[t * n_topo : (t + 1) * n_topo] for t in range(n_topo)]
            # The relationship diagonal over the same canonical order
            # (actual shipped A diagonal, inbreeding-aware): the
            # per-individual genetic-variance denominator for
            # reliability, carried by value from the same pedigree job.
            a_diag = [flat_a[t * n_topo + t] for t in range(n_topo)]
            # Z: Random Effects over the expanded pedigree population.
            # One-hot over observed genotypes in canonical positions;
            # ancestor-only columns stay zero across all observation rows:
            # valid and important, never fabricated observations.
            Z = np.zeros((n_obs, n_topo))
            for i, r in enumerate(valid_rows):
                Z[i, topo_pos[r.germplasm_name]] = 1
            precision_note = (
                f"pedigree-derived precision from pedigree-relationship job "
                f"{relationship.code} over the expanded population of "
                f"{n_topo} individuals ({n_geno} observed genotypes + "
                f"{n_ancestors} ancestors)"
            )
            relationship_note = (
                f"pedigree-derived relationship (A) from pedigree-relationship "
                f"job {relationship.code} (inputs digest "
                f"{relationship.inputs_digest[:16]}…) over the expanded "
                f"population of {n_topo} individuals ({n_geno} observed "
                f"genotypes + {n_ancestors} ancestors)"
            )
            pedigree_refs = [relationship.public_id]
            pedigree_job_block = {
                "method": "pedigree-relationship",
                "kernel_version": relationship.kernel_version,
                "job_code": relationship.code,
                "job_public_id": relationship.public_id,
                "inputs_digest": relationship.inputs_digest,
                "replayed": relationship.replayed,
                "individuals": len(pedigree.individuals),
                "requested_individuals": n_geno,
                "ancestor_individuals": n_ancestors,
                "linked": list(pedigree.linked),
            }
            pedigree_source = PEDIGREE_AVAILABLE
            result_ids = list(pedigree.individuals)
            result_observed = [bool(flag) for flag in pedigree.observed]
        else:
            eye = np.eye(n_geno).tolist()
            a_inv_rows = eye
            a_rows = [row[:] for row in eye]
            a_diag = [1.0] * n_geno
            # Z over observed genotypes only: no ancestors exist on this
            # path, so the population is the analysis set.
            geno_pos = {g: i for i, g in enumerate(genotypes)}
            Z = np.zeros((n_obs, n_geno))
            for i, r in enumerate(valid_rows):
                Z[i, geno_pos[r.germplasm_name]] = 1
            n_topo = n_geno
            precision_note = (
                "identity precision (no pedigree records: "
                "NO_PEDIGREE_AVAILABLE; unrelated-founder assumption)"
            )
            relationship_note = (
                "identity relationship (no pedigree records: "
                "NO_PEDIGREE_AVAILABLE; unrelated-founder assumption)"
            )
            pedigree_source = NO_PEDIGREE
            result_ids = list(genotypes)
            result_observed = [True] * n_geno

        # 5. Variance Components via the compute cell (reml-ai), under the
        # relationship model resolved above. The fixed h2 = 0.3 assumption
        # is gone from this path: variance components are estimated from
        # the observations above by the versioned cell kernel with
        # V = varA*Z*A*Z' + varE*I. Anything the cell refuses
        # (insufficient data, no variation, non-PD relationship,
        # non-convergence, unreachable cell) returns here as an explicit
        # error, never a default — and never an identity fallback when a
        # pedigree was resolved.
        try:
            reml_inputs = build_reml_inputs(y, X.tolist(), Z.tolist(), a_rows)
        except RemlCellError as exc:
            return {"error": str(exc), "error_kind": "invalid"}

        # Neutral data-derived optimizer starting point (phenotypic
        # variance split evenly): a scale-aware init, not an estimate.
        init_var = var_p / 2.0
        studies_label = ",".join(sorted(study_db_ids)[:8])
        # Replication structure is data-derived from the request rows: with
        # at most one observation per genotype-environment cell, any
        # genotype-by-environment interaction is confounded with the
        # residual — the key caveat for interpreting a zero additive
        # variance outcome.
        cells = {(r.germplasm_name, r.study_name) for r in valid_rows}
        replication_note = (
            "single observation per genotype-environment cell: "
            "genotype-by-environment interaction is confounded with residual"
            if len(cells) == n_obs
            else "some genotype-environment cells carry replicates"
        )
        assumptions = (
            "reml-ai variance-component estimation for the estimate-from-db "
            "breeding-value workflow; model V=varA*Z*A*Z'+varE*I with "
            f"{relationship_note}; fixed effects are "
            f"one-hot environments; {n_obs} observations of trait {trait_db_id} "
            f"from studies [{studies_label}] across {n_geno} genotypes; "
            f"{replication_note}; initial "
            "variances data-derived (phenotypic variance split evenly); "
            "convergence tolerance 1e-8 log-variance score units, max 100 AI "
            "iterations"
        )
        try:
            estimate = await client.estimate(
                reml_inputs,
                assumptions=assumptions,
                init_var_a=init_var,
                init_var_e=init_var,
                source_refs=pedigree_refs,
            )
        except RemlCellRejectedError as exc:
            if exc.status in (401, 403):
                return {
                    "error": (
                        "Compute cell refused the estimation caller: "
                        f"{exc.code} (tenant/authorization not admitted)"
                    ),
                    "error_kind": "cell_denied",
                }
            return {
                "error": f"REML variance estimation failed: {exc.code}",
                "error_kind": "estimation_failed",
            }
        except (RemlCellTransportError, RemlCellError) as exc:
            return {
                "error": f"Compute cell unavailable for variance estimation: {exc}",
                "error_kind": "cell_unavailable",
            }

        var_g = estimate.var_a
        var_e = estimate.var_e
        h2 = estimate.heritability

        variance_provenance = {
            "method": "reml-ai",
            "kernel_version": estimate.kernel_version,
            "job_code": estimate.code,
            "job_public_id": estimate.public_id,
            "inputs_digest": estimate.inputs_digest,
            "iterations": estimate.iterations,
            "replayed": estimate.replayed,
            "observations": n_obs,
            "genotypes": n_geno,
            "pedigree_population": n_topo,
            "environments": n_env,
            "boundary_solution": estimate.boundary_solution,
            "boundary_kkt_score": estimate.boundary_kkt_score,
            "relationship_source": pedigree_source,
            "relationship_job": pedigree_job_block,
        }

        # 6. BLUP/MME in the compute cell, fed by the REML variances.
        # The local MME solve is retired from this path: the same y/X/Z
        # built above plus the estimated variances and the resolved
        # precision are submitted as a blup-mme job linked to the REML job
        # above. Interior and boundary states alike execute in the cell:
        # a certified varA = 0 arrives as the explicit zero solution, so
        # no infinite lambda is ever constructed here.
        try:
            blup_inputs = build_blup_inputs(
                y,
                X.tolist(),
                Z.tolist(),
                a_inv_rows,
                a_diag,
                var_g,
                var_e,
            )
        except RemlCellError as exc:
            return {"error": str(exc), "error_kind": "invalid"}

        blup_assumptions = (
            "blup-mme Henderson solve for the estimate-from-db "
            "breeding-value workflow; model y=Xb+Zu+e with V=varA*Z*A*Z'+"
            f"varE*I, R=varE*I; variances from reml-ai job {estimate.code} "
            f"(varA={var_g}, varE={var_e}); {precision_note}; "
            f"{replication_note}; PEV from the random-effect block of the "
            "inverse MME coefficient system and model-based reliability "
            "1-PEV/(varA*A_ii) over the canonical expanded population"
        )
        try:
            blup = await client.estimate_blup(
                blup_inputs,
                assumptions=blup_assumptions,
                reml_public_id=estimate.public_id,
            )
        except RemlCellRejectedError as exc:
            if exc.status in (401, 403):
                return {
                    "error": (
                        "Compute cell refused the BLUP caller: "
                        f"{exc.code} (tenant/authorization not admitted)"
                    ),
                    "error_kind": "cell_denied",
                }
            return {
                "error": f"BLUP/MME computation failed: {exc.code}",
                "error_kind": "estimation_failed",
            }
        except (RemlCellTransportError, RemlCellError) as exc:
            return {
                "error": f"Compute cell unavailable for BLUP/MME: {exc}",
                "error_kind": "cell_unavailable",
            }

        if len(blup.breeding_values) != n_topo:
            return {
                "error": (
                    "Compute cell BLUP solution does not match the expanded "
                    f"pedigree population ({len(blup.breeding_values)} != {n_topo})"
                ),
                "error_kind": "cell_unavailable",
            }

        blup_provenance = {
            "method": "blup-mme",
            "kernel_version": blup.kernel_version,
            "job_code": blup.code,
            "job_public_id": blup.public_id,
            "inputs_digest": blup.inputs_digest,
            "replayed": blup.replayed,
            "boundary_solution": blup.boundary_solution,
            "reliability_status": blup.reliability_status,
            "upstream_reml_job": estimate.public_id,
        }

        # 7. Format Results. u[j] belongs to pedigree position j
        # (expanded pedigree ordering, positions preserved verbatim
        # through the cell): observed genotypes by name, ancestors by
        # authoritative public-id string, each marked. PEV and
        # reliability are consumed verbatim from the authoritative cell
        # result — model-based consequences of the same MME that
        # produced the EBVs, never recomputed or defaulted here.
        # Ranking stays by EBV (unchanged definition); reliability is
        # an accompanying metric, never a ranking adjustment.
        is_boundary = blup.boundary_solution
        h2_source = "reml-ai-boundary" if estimate.boundary_solution else "reml-ai-estimated"
        results = []
        for i, name in enumerate(result_ids):
            ebv = blup.breeding_values[i]
            rel = blup.reliability[i]
            results.append(
                {
                    "individual_id": name,
                    "observed": result_observed[i],
                    "ebv": round(float(ebv), 4),
                    "pev": round(float(blup.pev[i]), 6),
                    "reliability": None if rel is None else round(float(rel), 4),
                    "reliability_status": blup.reliability_status,
                    "rank": 0,  # Will sort next
                }
            )

        # Sort
        results.sort(key=lambda x: x["ebv"], reverse=True)
        for i, res in enumerate(results):
            res["rank"] = i + 1

        response = {
            "trait": "Yield (DB)",
            "heritability_used": h2,
            "heritability_source": h2_source,
            "genetic_variance": var_g,
            "residual_variance": var_e,
            "variance_components": variance_provenance,
            "blup_job": blup_provenance,
            "pedigree_source": pedigree_source,
            "pedigree_job": pedigree_job_block,
            "method": "BLUP (MME)",
            "breeding_values": results,
        }
        if is_boundary:
            response["note"] = (
                "Boundary optimum: no additive genetic variance "
                "identified in these observations; EBVs and PEVs are "
                "identically zero while reliability is undefined "
                "(UNDEFINED_ZERO_GENETIC_VARIANCE), not zero."
            )
        return response


# Singleton instance
breeding_value_service = BreedingValueService()
