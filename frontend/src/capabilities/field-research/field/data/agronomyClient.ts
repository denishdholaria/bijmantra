import { ApiClientCore } from "@/lib/api/core/client";
import { platformTransport } from "@/platform/auth/transport";
import {
  Crop, CropCreate,
  Field, FieldCreate,
  SoilProfile, SoilProfileCreate,
  Season, SeasonCreate,
  FarmingPractice, FarmingPracticeCreate,
  FertilizerRequest, FertilizerResponse
} from '@/capabilities/field-research/field/domain/agronomyTypes';

const API_BASE_URL = '/api/v2/agronomy';

/**
 * Capability-owned Agronomy data service.
 *
 * Ownership: capabilities/field-research/field/data
 * Transport: ApiClientCore (canonical ordinary HTTP path).
 *
 * Paths, methods, request/response shapes are unchanged from the previous
 * Axios implementation — this is a transport swap, not an endpoint redesign.
 */
export class AgronomyDataService {
  constructor(private client: ApiClientCore) {}

  // Crops
  getCrops(): Promise<Crop[]> {
    return this.client.get<Crop[]>(`${API_BASE_URL}/crops`);
  }
  getCrop(id: number): Promise<Crop> {
    return this.client.get<Crop>(`${API_BASE_URL}/crops/${id}`);
  }
  createCrop(data: CropCreate): Promise<Crop> {
    return this.client.post<Crop>(`${API_BASE_URL}/crops`, data);
  }
  updateCrop(id: number, data: Partial<CropCreate>): Promise<Crop> {
    return this.client.put<Crop>(`${API_BASE_URL}/crops/${id}`, data);
  }
  deleteCrop(id: number): Promise<void> {
    return this.client.delete<void>(`${API_BASE_URL}/crops/${id}`);
  }

  // Fields
  getFields(): Promise<Field[]> {
    return this.client.get<Field[]>(`${API_BASE_URL}/fields`);
  }
  getField(id: number): Promise<Field> {
    return this.client.get<Field>(`${API_BASE_URL}/fields/${id}`);
  }
  createField(data: FieldCreate): Promise<Field> {
    return this.client.post<Field>(`${API_BASE_URL}/fields`, data);
  }
  updateField(id: number, data: Partial<FieldCreate>): Promise<Field> {
    return this.client.put<Field>(`${API_BASE_URL}/fields/${id}`, data);
  }
  deleteField(id: number): Promise<void> {
    return this.client.delete<void>(`${API_BASE_URL}/fields/${id}`);
  }

  // Soil Profiles
  getSoilProfiles(): Promise<SoilProfile[]> {
    return this.client.get<SoilProfile[]>(`${API_BASE_URL}/soil-profiles`);
  }
  getSoilProfile(id: number): Promise<SoilProfile> {
    return this.client.get<SoilProfile>(`${API_BASE_URL}/soil-profiles/${id}`);
  }
  createSoilProfile(data: SoilProfileCreate): Promise<SoilProfile> {
    return this.client.post<SoilProfile>(`${API_BASE_URL}/soil-profiles`, data);
  }
  updateSoilProfile(id: number, data: Partial<SoilProfileCreate>): Promise<SoilProfile> {
    return this.client.put<SoilProfile>(`${API_BASE_URL}/soil-profiles/${id}`, data);
  }
  deleteSoilProfile(id: number): Promise<void> {
    return this.client.delete<void>(`${API_BASE_URL}/soil-profiles/${id}`);
  }

  // Seasons
  getSeasons(): Promise<Season[]> {
    return this.client.get<Season[]>(`${API_BASE_URL}/seasons`);
  }
  getSeason(id: number): Promise<Season> {
    return this.client.get<Season>(`${API_BASE_URL}/seasons/${id}`);
  }
  createSeason(data: SeasonCreate): Promise<Season> {
    return this.client.post<Season>(`${API_BASE_URL}/seasons`, data);
  }
  updateSeason(id: number, data: Partial<SeasonCreate>): Promise<Season> {
    return this.client.put<Season>(`${API_BASE_URL}/seasons/${id}`, data);
  }
  deleteSeason(id: number): Promise<void> {
    return this.client.delete<void>(`${API_BASE_URL}/seasons/${id}`);
  }

  // Farming Practices
  getFarmingPractices(): Promise<FarmingPractice[]> {
    return this.client.get<FarmingPractice[]>(`${API_BASE_URL}/farming-practices`);
  }
  getFarmingPractice(id: number): Promise<FarmingPractice> {
    return this.client.get<FarmingPractice>(`${API_BASE_URL}/farming-practices/${id}`);
  }
  createFarmingPractice(data: FarmingPracticeCreate): Promise<FarmingPractice> {
    return this.client.post<FarmingPractice>(`${API_BASE_URL}/farming-practices`, data);
  }
  updateFarmingPractice(id: number, data: Partial<FarmingPracticeCreate>): Promise<FarmingPractice> {
    return this.client.put<FarmingPractice>(`${API_BASE_URL}/farming-practices/${id}`, data);
  }
  deleteFarmingPractice(id: number): Promise<void> {
    return this.client.delete<void>(`${API_BASE_URL}/farming-practices/${id}`);
  }

  // Fertilizer
  calculateFertilizer(data: FertilizerRequest): Promise<FertilizerResponse> {
    return this.client.post<FertilizerResponse>(`${API_BASE_URL}/fertilizer/calculate`, data);
  }
}

// Capability-owned service instance. The transport is the platform-owned
// canonical `ApiClientCore` (`platform/auth/transport`), whose credentials
// mirror the auth store lifecycle via `attachAuthTransportSync()` at app
// startup. The service depends only on the `ApiClientCore` abstraction —
// the legacy `apiClient` service registry is not involved.
const agronomyService = new AgronomyDataService(platformTransport);

/**
 * Compatibility export — existing consumer contract, same boundary.
 * Delegates to the canonical ApiClientCore-based service above.
 * No consumer changes required.
 */
export const agronomyApi = {
  // Crops
  getCrops: (): Promise<Crop[]> => agronomyService.getCrops(),
  getCrop: (id: number): Promise<Crop> => agronomyService.getCrop(id),
  createCrop: (data: CropCreate): Promise<Crop> => agronomyService.createCrop(data),
  updateCrop: (id: number, data: Partial<CropCreate>): Promise<Crop> => agronomyService.updateCrop(id, data),
  deleteCrop: (id: number): Promise<void> => agronomyService.deleteCrop(id),

  // Fields
  getFields: (): Promise<Field[]> => agronomyService.getFields(),
  getField: (id: number): Promise<Field> => agronomyService.getField(id),
  createField: (data: FieldCreate): Promise<Field> => agronomyService.createField(data),
  updateField: (id: number, data: Partial<FieldCreate>): Promise<Field> => agronomyService.updateField(id, data),
  deleteField: (id: number): Promise<void> => agronomyService.deleteField(id),

  // Soil Profiles
  getSoilProfiles: (): Promise<SoilProfile[]> => agronomyService.getSoilProfiles(),
  getSoilProfile: (id: number): Promise<SoilProfile> => agronomyService.getSoilProfile(id),
  createSoilProfile: (data: SoilProfileCreate): Promise<SoilProfile> => agronomyService.createSoilProfile(data),
  updateSoilProfile: (id: number, data: Partial<SoilProfileCreate>): Promise<SoilProfile> =>
    agronomyService.updateSoilProfile(id, data),
  deleteSoilProfile: (id: number): Promise<void> => agronomyService.deleteSoilProfile(id),

  // Seasons
  getSeasons: (): Promise<Season[]> => agronomyService.getSeasons(),
  getSeason: (id: number): Promise<Season> => agronomyService.getSeason(id),
  createSeason: (data: SeasonCreate): Promise<Season> => agronomyService.createSeason(data),
  updateSeason: (id: number, data: Partial<SeasonCreate>): Promise<Season> => agronomyService.updateSeason(id, data),
  deleteSeason: (id: number): Promise<void> => agronomyService.deleteSeason(id),

  // Farming Practices
  getFarmingPractices: (): Promise<FarmingPractice[]> => agronomyService.getFarmingPractices(),
  getFarmingPractice: (id: number): Promise<FarmingPractice> => agronomyService.getFarmingPractice(id),
  createFarmingPractice: (data: FarmingPracticeCreate): Promise<FarmingPractice> =>
    agronomyService.createFarmingPractice(data),
  updateFarmingPractice: (id: number, data: Partial<FarmingPracticeCreate>): Promise<FarmingPractice> =>
    agronomyService.updateFarmingPractice(id, data),
  deleteFarmingPractice: (id: number): Promise<void> => agronomyService.deleteFarmingPractice(id),

  // Fertilizer
  calculateFertilizer: (data: FertilizerRequest): Promise<FertilizerResponse> =>
    agronomyService.calculateFertilizer(data),
};
