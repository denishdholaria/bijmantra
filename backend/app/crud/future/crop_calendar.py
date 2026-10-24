"""
CRUD operations for Crop Calendar
"""

from brain.shared import CRUDBase
from app.modules.crop_calendar.models import CropCalendar
from app.schemas.future.crop_calendar import CropCalendarCreate, CropCalendarUpdate


class CRUDCropCalendar(CRUDBase[CropCalendar, CropCalendarCreate, CropCalendarUpdate]):
    """CRUD operations for CropCalendar"""

    pass


crop_calendar = CRUDCropCalendar(CropCalendar)
