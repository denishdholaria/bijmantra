"""
Genomics Domain Router Aggregator

Composes all genomics-related routers into a single mountable router.
"""

from fastapi import APIRouter

from . import (
    bioinformatics,
    genomic_selection,
    genotyping,
    gwas,
    gxe,
    haplotype,
    ld,
    mas,
    molecular_breeding,
    parentage,
    phenomic_selection,
    population_genetics,
    population_structure,
    qtl_mapping,
)


router = APIRouter()

# Genomic Selection and Prediction
router.include_router(genomic_selection.router, tags=["Genomic Selection"])
router.include_router(phenomic_selection.router, tags=["Phenomic Selection"])

# Genotyping and Markers
router.include_router(genotyping.router, tags=["BrAPI Genotyping"])
router.include_router(mas.router, tags=["Marker-Assisted Selection"])

# QTL and Association Mapping
router.include_router(qtl_mapping.router, tags=["QTL Mapping"])
router.include_router(gwas.router, tags=["GWAS"])
router.include_router(gxe.router, tags=["G×E Analysis"])

# Population Genetics
router.include_router(population_genetics.router, tags=["Population Genetics"])
router.include_router(population_structure.router, tags=["Population Structure"])
router.include_router(ld.router, tags=["Linkage Disequilibrium"])
router.include_router(haplotype.router, tags=["Haplotype Analysis"])

# Molecular Breeding
router.include_router(molecular_breeding.router, tags=["Molecular Breeding"])
router.include_router(parentage.router, tags=["Parentage Analysis"])

# Bioinformatics
router.include_router(bioinformatics.router, tags=["Bioinformatics"])

genomics_router = router
