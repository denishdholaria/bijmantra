"""
Reference Data Seeder

Seeds essential reference data that is required for the application to function.
This seeder ALWAYS runs regardless of SEED_DEMO_DATA setting.

Reference data includes:
- Breeding methods (standard methods used across all breeding programs)
- Observation scales (standard measurement scales)
- Standard traits (common traits used in plant breeding)

This data is NOT demo data; it is foundational reference data used by the
legacy prototype runtime.
"""

import logging

from .base import BaseSeeder, register_seeder


logger = logging.getLogger(__name__)


# Standard breeding methods (BrAPI compliant)
BREEDING_METHODS = [
    {
        "name": "Single Seed Descent",
        "abbreviation": "SSD",
        "description": "Advancing generations by selecting a single seed from each plant",
    },
    {
        "name": "Pedigree Selection",
        "abbreviation": "PED",
        "description": "Selection based on pedigree and individual plant performance",
    },
    {
        "name": "Bulk Population",
        "abbreviation": "BULK",
        "description": "Advancing generations by bulking seeds from selected plants",
    },
    {
        "name": "Backcross",
        "abbreviation": "BC",
        "description": "Repeated crossing to a recurrent parent to transfer specific traits",
    },
    {
        "name": "Doubled Haploid",
        "abbreviation": "DH",
        "description": "Production of homozygous lines through chromosome doubling of haploids",
    },
    {
        "name": "Marker Assisted Selection",
        "abbreviation": "MAS",
        "description": "Selection using molecular markers linked to traits of interest",
    },
    {
        "name": "Genomic Selection",
        "abbreviation": "GS",
        "description": "Selection based on genomic estimated breeding values",
    },
    {
        "name": "Recurrent Selection",
        "abbreviation": "RS",
        "description": "Cyclic selection to improve population mean",
    },
]


@register_seeder
class ReferenceDataSeeder(BaseSeeder):
    """
    Seeds essential reference data required for application functionality.

    This seeder ALWAYS runs - it is not controlled by SEED_DEMO_DATA.
    Reference data is foundational, not demo data.
    """

    name = "reference_data"
    description = "Essential reference data (breeding methods, scales, traits)"
    is_demo_data = False

    def should_run(self, env: str = "dev") -> bool:
        """
        Reference data should run in every legacy-prototype environment.
        Override base class to ignore SEED_DEMO_DATA setting.
        """
        # Reference data is needed in all environments
        return True

    def seed(self) -> int:
        """Seed reference data into the database."""
        from app.models.core import Organization
        from app.models.germplasm import BreedingMethod

        count = 0

        # Breeding methods are global reference data — assign to org 1 (system org).
        # Fall back to the first available org if org 1 doesn't exist yet.
        system_org = self.db.query(Organization).filter(Organization.id == 1).first()
        if system_org is None:
            system_org = self.db.query(Organization).order_by(Organization.id).first()
        if system_org is None:
            logger.warning("No organization found; skipping breeding method seed")
            return 0

        # Seed breeding methods
        for method_data in BREEDING_METHODS:
            existing = (
                self.db.query(BreedingMethod)
                .filter(BreedingMethod.abbreviation == method_data["abbreviation"])
                .first()
            )

            if existing:
                continue

            method = BreedingMethod(
                organization_id=system_org.id,
                breeding_method_name=method_data["name"],
                abbreviation=method_data["abbreviation"],
                description=method_data["description"],
            )
            self.db.add(method)
            count += 1
            logger.info(f"Added breeding method: {method_data['name']}")

        self.db.commit()
        logger.info(f"Seeded {count} reference data records")
        return count

    def clear(self) -> int:
        """
        Clear reference data.

        WARNING: This should rarely be called as reference data is foundational.
        """
        from app.models.germplasm import BreedingMethod

        count = 0

        # Only clear breeding methods we seeded (by abbreviation)
        abbreviations = [m["abbreviation"] for m in BREEDING_METHODS]
        deleted = (
            self.db.query(BreedingMethod)
            .filter(BreedingMethod.abbreviation.in_(abbreviations))
            .delete(synchronize_session=False)
        )
        count += deleted

        self.db.commit()
        logger.info(f"Cleared {count} reference data records")
        return count
