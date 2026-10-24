"""
Data Domain Router Aggregator
Composes all data-related routers into a single mountable router
"""

from fastapi import APIRouter

from . import (
    csv_mapper,
    data_dictionary,
    data_quality,
    data_sync,
    data_validation,
    data_visualization,
    etl,
    export,
    fair_metadata,
    federated_assets,
    import_api,
    knowledge_graph,
    offline_sync,
    quick_entry,
)


router = APIRouter()

# Data management and quality
router.include_router(data_dictionary.router, tags=["Data Dictionary"])
router.include_router(data_quality.router, tags=["Data Quality"])
router.include_router(data_validation.router, tags=["Data Validation"])
router.include_router(data_sync.router, tags=["Data Sync"])
router.include_router(offline_sync.router, tags=["Offline Sync"])
router.include_router(fair_metadata.router, tags=["FAIR Metadata"])
router.include_router(federated_assets.router, tags=["Federated Assets"])
router.include_router(knowledge_graph.router, tags=["Knowledge Graph"])

# Data import/export
router.include_router(import_api.router, tags=["Data Import"])
router.include_router(export.router, tags=["Data Export"])
router.include_router(etl.router, tags=["ETL"])

# Data entry and visualization
router.include_router(quick_entry.router, tags=["Quick Entry"])
router.include_router(data_visualization.router, tags=["Data Visualization"])

# CSV mapping
router.include_router(csv_mapper.router, tags=["CSV Mapper"])

data_router = router
