import { ApiClientCore } from "@/lib/api/core/client";

export interface GermplasmAttribute {
  attributeDbId: string;
  attributeName: string;
  attributeCategory?: string;
  attributeDescription?: string;
  dataType?: string;
  commonCropName?: string;
  values?: string[];
}

export interface GermplasmAttributeValue {
  attributeValueDbId: string;
  attributeDbId: string;
  attributeName: string;
  germplasmDbId: string;
  germplasmName: string;
  value: string;
  determinedDate?: string | null;
}

export class GermplasmAttributesService {
  constructor(private client: ApiClientCore) {}
  async getAttributes(params?: {
    attributeCategory?: string;
    pageSize?: number;
    page?: number;
  }): Promise<{ result: { data: GermplasmAttribute[] } }> {
    const searchParams = new URLSearchParams();
    if (params?.attributeCategory)
      searchParams.set("attributeCategory", params.attributeCategory);
    if (params?.pageSize)
      searchParams.set("pageSize", params.pageSize.toString());
    if (params?.page) searchParams.set("page", params.page.toString());
    const query = searchParams.toString();
    return this.client.get<{ result: { data: GermplasmAttribute[] } }>(
      `/brapi/v2/attributes${query ? `?${query}` : ""}`
    );
  }

  async getAttribute(
    attributeDbId: string,
  ): Promise<{ result: GermplasmAttribute }> {
    return this.client.get<{ result: GermplasmAttribute }>(`/brapi/v2/attributes/${attributeDbId}`);
  }

  async getCategories(): Promise<{ result: { data: string[] } }> {
    return this.client.get<{ result: { data: string[] } }>("/brapi/v2/attributes/categories");
  }

  async createAttribute(
    data: Partial<GermplasmAttribute>,
  ): Promise<{ result: { data: GermplasmAttribute[] } }> {
    return this.client.post<{ result: { data: GermplasmAttribute[] } }>(
      "/brapi/v2/attributes",
      [data]
    );
  }

  async updateAttribute(
    attributeDbId: string,
    data: Partial<GermplasmAttribute>,
  ): Promise<{ result: GermplasmAttribute }> {
    return this.client.put<{ result: GermplasmAttribute }>(
      `/brapi/v2/attributes/${attributeDbId}`,
      data
    );
  }

  async deleteAttribute(attributeDbId: string): Promise<any> {
    return this.client.delete(`/brapi/v2/attributes/${attributeDbId}`);
  }

  async createAttributeValue(data: {
    attributeDbId: string;
    attributeName?: string;
    germplasmDbId: string;
    germplasmName?: string;
    value: string;
    determinedDate?: string;
  }): Promise<{ result: { data: GermplasmAttributeValue[] } }> {
    return this.client.post<{ result: { data: GermplasmAttributeValue[] } }>(
      "/brapi/v2/attributevalues",
      [data]
    );
  }

  async updateAttributeValue(
    attributeValueDbId: string,
    data: {
      value?: string;
      determinedDate?: string;
    }
  ): Promise<{ result: GermplasmAttributeValue }> {
    return this.client.put<{ result: GermplasmAttributeValue }>(
      `/brapi/v2/attributevalues/${attributeValueDbId}`,
      data
    );
  }

  async deleteAttributeValue(attributeValueDbId: string): Promise<any> {
    return this.client.delete(`/brapi/v2/attributevalues/${attributeValueDbId}`);
  }

  async getAttributeValues(params?: {
    germplasmDbId?: string;
    germplasmName?: string;
    attributeDbId?: string;
    attributeName?: string;
    page?: number;
    pageSize?: number;
  }): Promise<{ result: GermplasmAttributeValue[] }> {
    const searchParams = new URLSearchParams();
    if (params?.germplasmDbId)
      searchParams.set("germplasmDbId", params.germplasmDbId);
    if (params?.germplasmName)
      searchParams.set("germplasmName", params.germplasmName);
    if (params?.attributeDbId)
      searchParams.set("attributeDbId", params.attributeDbId);
    if (params?.attributeName)
      searchParams.set("attributeName", params.attributeName);
    if (params?.page !== undefined)
      searchParams.set("page", params.page.toString());
    if (params?.pageSize !== undefined)
      searchParams.set("pageSize", params.pageSize.toString());
    const query = searchParams.toString();
    return this.client.get<{ result: GermplasmAttributeValue[] }>(
      `/brapi/v2/attributevalues${query ? `?${query}` : ""}`
    );
  }
}
