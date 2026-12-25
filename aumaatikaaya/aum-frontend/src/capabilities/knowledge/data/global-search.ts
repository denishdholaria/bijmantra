import { ApiClientCore } from "@/lib/api/core/client";
import { BrAPIListResponse } from "@/lib/api/core/types";

export class GlobalSearchService {
  constructor(private client: ApiClientCore) {}

  async searchGermplasm(searchRequest: any) {
    return this.client.post<BrAPIListResponse<any>>("/brapi/v2/search/germplasm", searchRequest);
  }

  async searchObservations(searchRequest: any) {
    return this.client.post<BrAPIListResponse<any>>("/brapi/v2/search/observations", searchRequest);
  }

  async searchStudies(searchRequest: any) {
    return this.client.post<BrAPIListResponse<any>>("/brapi/v2/search/studies", searchRequest);
  }
}
