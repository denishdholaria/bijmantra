"""Inventory domain router aggregator."""
from fastapi import APIRouter

from . import (
    barcode,
    label_printing,
    processing,
    seed_inventory,
    traceability,
    warehouse,
)

router = APIRouter()

# Seed inventory management
router.include_router(seed_inventory.router, tags=["Seed Inventory"])

# Traceability and tracking
router.include_router(traceability.router, tags=["Seed Traceability"])

# Warehouse management
router.include_router(warehouse.router, tags=["Warehouse Management"])

# Processing operations
router.include_router(processing.router, tags=["Seed Processing"])

# Label printing
router.include_router(label_printing.router, tags=["Label Printing"])

# Barcode and QR code management
router.include_router(barcode.router, tags=["Barcode/QR"])

inventory_router = router
