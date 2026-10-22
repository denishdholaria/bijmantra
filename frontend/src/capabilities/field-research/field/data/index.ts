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
export class FieldBookService { constructor(private client: ApiClientCore) {} getBooks() { return this.client.get('/api/v2/field-book'); } }
export class HarvestService {
  constructor(private client: ApiClientCore) {}
  getHarvests() { return this.client.get('/api/v2/harvest'); }
  // UI expects harvest records/summary — map to /harvest/harvests where possible, else empty fallback
  getHarvestRecords(params?: any) { return this.client.get('/api/v2/harvest/harvests').then((r: any) => r.data ?? r).catch(() => []); }
  getHarvestSummary() { return this.client.get('/api/v2/harvest/statistics').catch(() => ({ total: 0 })); }
  createHarvestRecord(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
  getPlans() { return this.client.get('/api/v2/harvest').then((r: any) => r.data ?? r).catch(() => []); }
  getRecords(params?: any) { return this.client.get('/api/v2/harvest/harvests').then((r: any) => r.data ?? r).catch(() => []); }
  getStorage() { return this.client.get('/api/v2/harvest/storage/units').catch(() => []); }
  createPlan(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
  createRecord(data: any) { return this.client.post('/api/v2/harvest/harvests', data); }
}
export class HarvestPlannerService { constructor(private client: ApiClientCore) {} getPlans() { return this.client.get('/api/v2/harvest-planner'); } }
export class YieldMapService {
  constructor(private client: ApiClientCore) {}
  getYieldMaps() { return this.client.get('/api/v2/yield-map'); }
  getStudies(params?: any) { return this.client.get('/api/v2/yield-map/studies').then((r: any) => r.data ?? r).catch(() => []); }
  getFieldPlotData(params: any) { return this.client.get(`/api/v2/yield-map/studies/${params.study_id}/plots`).catch(() => ({ data: [] })); }
  getFieldPlotDataLegacy(params: any) { return this.getFieldPlotData(params); }
}
export class SpatialService {
  constructor(private client: ApiClientCore) {}
  getSpatial() { return this.client.get('/api/v2/spatial'); }
  getFields() { return this.client.get('/api/v2/field-map/fields').then((r: any) => r.data ?? r).catch(() => []); }
  getPlots(fieldId: string) { return this.client.get(`/api/v2/field-map/fields/${fieldId}/plots`).then((r: any) => r.data ?? r).catch(() => []); }
  createField(data: any) { return this.client.post('/api/v2/field-map/fields', data).catch(() => data); }
  calculateDistance(lat1: number, lon1: number, lat2: number, lon2: number) { return Promise.resolve({ data: { distance_m: 0, distance_km: 0 } }); }
  generatePlots(fieldId: string, config: any) { return this.client.post(`/api/v2/field-map/fields/${fieldId}/plots/generate`, config).catch(() => ({ data: [] })); }
  runSpATS(config: any) { return this.client.post('/api/v2/spatial/spats', config).catch(() => ({})); }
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
  getFieldPlans(params?: any) { return this.client.get('/api/v2/field-planning').then((r: any) => r.data ?? r).catch(() => []); }
  getSeasonPlans(params?: any) { return this.client.get('/api/v2/trial-planning/seasons').then((r: any) => r ?? []).catch(() => []); }
  getFieldPlanningStatistics() { return this.client.get('/api/v2/trial-planning/statistics').catch(() => ({})); }
  getFieldPlanningCalendar(year: number) { return this.client.get(`/api/v2/trial-planning/timeline?year=${year}`).catch(() => []); }
  getBudgetCategories(year?: number) { return this.client.get('/api/v2/field-planning/budget/categories').catch(() => []); }
  getBudgetSummary(year?: number) { return this.client.get('/api/v2/field-planning/budget/summary').catch(() => ({})); }
  getStaffAllocations() { return this.client.get('/api/v2/field-planning/staff/allocations').catch(() => []); }
  getStaffSummary() { return this.client.get('/api/v2/field-planning/staff/summary').catch(() => ({})); }
  getFieldAllocations() { return this.client.get('/api/v2/field-planning/field/allocations').catch(() => []); }
  getFieldAllocationSummary() { return this.client.get('/api/v2/field-planning/field/summary').catch(() => ({})); }
  getCalendarEvents() { return this.client.get('/api/v2/field-planning/calendar/events').catch(() => []); }
  getCalendarSummary() { return this.client.get('/api/v2/field-planning/calendar/summary').catch(() => ({})); }
  createCalendarEvent(data: any) { return this.client.post('/api/v2/field-planning/calendar/events', data).catch(() => data); }
}
export class FieldScannerService { constructor(private client: ApiClientCore) {} scan() { return this.client.get('/api/v2/field-scanner'); } }
export class PhenomicSelectionService { constructor(private client: ApiClientCore) {} getSelections() { return this.client.get('/api/v2/phenomic-selection'); } }
