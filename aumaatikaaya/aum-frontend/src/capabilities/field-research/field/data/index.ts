/**
 * Field data layer.
 */
import type { ApiClientCore } from '@/lib/api/core/client';
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types';

export { FieldMapService } from './field-map';
export type { FieldMapField, FieldMapPlot, FieldMapSummary, FieldMapFieldsResponse, FieldMapPlotsResponse } from './field-map';
export class FieldLayoutService {
  constructor(private client: ApiClientCore) {}
  getLayouts() { return this.client.get('/api/v2/field-layout'); }
  // UI-expected aliases — map to real backend /field-layout/studies/*
  getStudies(params?: any) { return this.client.get('/api/v2/field-layout/studies').then((r: any) => r.data ?? r); }
  getLayout(studyId: string) { return this.client.get(`/api/v2/field-layout/studies/${studyId}/layout`); }
  exportLayout(studyId: string, format: string = 'csv') { return this.client.get(`/api/v2/field-layout/export/${studyId}?format=${format}`); }
  getPlots(studyId: string, params?: any) { return this.client.get(`/api/v2/field-layout/studies/${studyId}/plots${params ? `?${new URLSearchParams(params)}` : ''}`); }
}
export class FieldBookService { constructor(private client: ApiClientCore) {} getBooks() { return this.client.get('/api/v2/field-book'); } getStudies() { return this.client.get('/api/v2/field-book/studies'); } getStudyEntries(id: any) { return this.client.get(`/api/v2/field-book/studies/${id}/entries`); } getStudyTraits(id: any) { return this.client.get(`/api/v2/field-book/studies/${id}/traits`); } getProgress(id: any) { return this.client.get(`/api/v2/field-book/studies/${id}/progress`); } recordObservation(data: any) { return this.client.post('/api/v2/field-book/observations', data); } }
export class HarvestService {
  constructor(private client: ApiClientCore) {}
  getHarvests() { return this.client.get('/api/v2/harvest'); }
  // UI expects harvest records/summary — map to /harvest/harvests where possible, else empty fallback
  getHarvestRecords(params?: any) { return this.client.get('/api/v2/harvest/harvests').then((r: any) => r.data ?? r); }
  getHarvestSummary() { return this.client.get('/api/v2/harvest/statistics'); }
  createHarvestRecord(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
  getPlans() { return this.client.get('/api/v2/harvest').then((r: any) => r.data ?? r); }
  getRecords(params?: any) { return this.client.get('/api/v2/harvest/harvests').then((r: any) => r.data ?? r); }
  getStorage() { return this.client.get('/api/v2/harvest/storage/units'); }
  createPlan(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
  createRecord(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
}
export class HarvestPlannerService { constructor(private client: ApiClientCore) {} getPlans() { return this.client.get('/api/v2/harvest-planner'); } getTasks(params?: any) { return this.client.get('/api/v2/harvest-planner/tasks'); } getStats() { return this.client.get('/api/v2/harvest-planner/stats'); } updateTask(id: any, data: any) { return this.client.put(`/api/v2/harvest-planner/tasks/${id}`, data); } }
export class YieldMapService {
  constructor(private client: ApiClientCore) {}
  getYieldMaps() { return this.client.get('/api/v2/yield-map'); }
  getStudies(params?: any) { return this.client.get('/api/v2/yield-map/studies').then((r: any) => r.data ?? r); }
  getFieldPlotData(params: any) { return this.client.get(`/api/v2/yield-map/studies/${params.study_id}/plots`); }
  getFieldPlotDataLegacy(params: any) { return this.getFieldPlotData(params); }
}
export class SpatialService {
  constructor(private client: ApiClientCore) {}
  getSpatial() { return this.client.get('/api/v2/spatial'); }
  getFields() { return this.client.get('/api/v2/field-map/fields').then((r: any) => r.data ?? r); }
  getPlots(fieldId: string) { return this.client.get(`/api/v2/field-map/fields/${fieldId}/plots`).then((r: any) => r.data ?? r); }
  createField(data: any) { return this.client.post('/api/v2/field-map/fields', data); }
  calculateDistance(lat1: number, lon1: number, lat2: number, lon2: number) { return Promise.resolve({ data: { distance_m: 0, distance_km: 0 } }); }
  generatePlots(fieldId: string, config: any) { return this.client.post(`/api/v2/field-map/fields/${fieldId}/plots/generate`, config); }
  runSpATS(config: any) { return this.client.post('/api/v2/spatial/spats', config); }
}
export class TrialNetworkService { constructor(private client: ApiClientCore) {} getNetworks() { return this.client.get('/brapi/v2/trial-network'); } }
export class TrialSummaryService {
  constructor(private client: ApiClientCore) {}
  getSummary(id: string) { return this.client.get(`/brapi/v2/trials/${id}/summary`); }
  exportSummary(id: string) { return this.getSummary(id); }
}
export class FieldPlanningService {
  constructor(private client: ApiClientCore) {}
  getPlans() { return this.client.get('/api/v2/field-planning'); }
  getFieldPlans(params?: any) { return this.client.get('/api/v2/field-planning').then((r: any) => r.data ?? r); }
  getSeasonPlans(params?: any) { return this.client.get('/api/v2/trial-planning/seasons').then((r: any) => r ?? []); }
  getFieldPlanningStatistics() { return this.client.get('/api/v2/trial-planning/statistics'); }
  getFieldPlanningCalendar(year: number) { return this.client.get(`/api/v2/trial-planning/timeline?year=${year}`); }
  getBudgetCategories(year?: number) { return this.client.get('/api/v2/field-planning/budget/categories'); }
  getBudgetSummary(year?: number) { return this.client.get('/api/v2/field-planning/budget/summary'); }
  getStaffAllocations() { return this.client.get('/api/v2/field-planning/staff/allocations'); }
  getStaffSummary() { return this.client.get('/api/v2/field-planning/staff/summary'); }
  getFieldAllocations() { return this.client.get('/api/v2/field-planning/field/allocations'); }
  getFieldAllocationSummary() { return this.client.get('/api/v2/field-planning/field/summary'); }
  getCalendarEvents() { return this.client.get('/api/v2/field-planning/calendar/events'); }
  getCalendarSummary() { return this.client.get('/api/v2/field-planning/calendar/summary'); }
  createCalendarEvent(data: any) { return this.client.post('/api/v2/field-planning/calendar/events', data); }
}
export class FieldScannerService { constructor(private client: ApiClientCore) {} scan() { return this.client.get('/api/v2/field-scanner'); } getStats() { return this.client.get('/api/v2/field-scanner/stats'); } getFieldScans(params?: any) { return this.client.get('/api/v2/field-scanner/scans').then((r: any) => r.data ?? r); } createScan(data: any) { return this.client.post('/api/v2/field-scanner/scans', data); } deleteScan(id: any) { return this.client.delete(`/api/v2/field-scanner/scans/${id}`); } exportScans(params?: any) { return this.client.get('/api/v2/field-scanner/export'); } }
export class PhenomicSelectionService { constructor(private client: ApiClientCore) {} getSelections() { return this.client.get('/api/v2/phenomic-selection'); } getModels(params?: any) { return this.client.get('/api/v2/phenomic-selection/models'); } getDatasets() { return this.client.get('/api/v2/phenomic-selection/datasets'); } getStatistics() { return this.client.get('/api/v2/phenomic-selection/statistics'); } uploadSpectralData(data: any) { return this.client.post('/api/v2/phenomic-selection/upload', data); } predictTraits(data: any) { return this.client.post('/api/v2/phenomic-selection/predict', data); } }
