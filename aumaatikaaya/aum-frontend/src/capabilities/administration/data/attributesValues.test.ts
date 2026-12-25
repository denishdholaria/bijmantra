import { describe, expect, it, vi } from 'vitest';

import type { ApiClientCore } from '@/lib/api/core/client';
import { GermplasmAttributesService } from './attributes';

function stubClient() {
  const get = vi.fn().mockResolvedValue({ result: [] });
  const post = vi.fn().mockResolvedValue({ result: { data: [] } });
  const put = vi.fn().mockResolvedValue({ result: {} });
  const del = vi.fn().mockResolvedValue({ result: { message: 'Attribute value deleted successfully' } });
  return { client: { get, post, put, delete: del } as unknown as ApiClientCore, get, post, put, del };
}

describe('GermplasmAttributesService.getAttributeValues', () => {
  it('requests the production BrAPI attribute-values endpoint with filters', async () => {
    const { client, get } = stubClient();
    const res = await new GermplasmAttributesService(client).getAttributeValues({
      germplasmDbId: 'g1',
      page: 0,
      pageSize: 100,
    });
    expect(get).toHaveBeenCalledWith(
      '/brapi/v2/attributevalues?germplasmDbId=g1&page=0&pageSize=100',
    );
    expect(res).toEqual({ result: [] });
  });

  it('omits unset filters from the query', async () => {
    const { client, get } = stubClient();
    await new GermplasmAttributesService(client).getAttributeValues();
    expect(get).toHaveBeenCalledWith('/brapi/v2/attributevalues');
  });
});

describe('GermplasmAttributesService.createAttributeValue', () => {
  it('posts the BrAPI identity payload as a single-item list', async () => {
    const { client, post } = stubClient();
    const res = await new GermplasmAttributesService(client).createAttributeValue({
      germplasmDbId: 'g1',
      germplasmName: 'IR64',
      attributeDbId: 'a1',
      attributeName: 'Plant Height',
      value: '110 cm',
      determinedDate: '2024-05-01',
    });
    expect(post).toHaveBeenCalledWith('/brapi/v2/attributevalues', [
      {
        germplasmDbId: 'g1',
        germplasmName: 'IR64',
        attributeDbId: 'a1',
        attributeName: 'Plant Height',
        value: '110 cm',
        determinedDate: '2024-05-01',
      },
    ]);
    expect(res).toEqual({ result: { data: [] } });
  });
});

describe('GermplasmAttributesService.updateAttributeValue', () => {
  it('puts only supported update fields against the row identity', async () => {
    const { client, put } = stubClient();
    await new GermplasmAttributesService(client).updateAttributeValue('av1', {
      value: '115 cm',
      determinedDate: '2024-06-01',
    });
    const [url, body] = put.mock.calls[0] as [string, Record<string, unknown>];
    expect(url).toBe('/brapi/v2/attributevalues/av1');
    expect(body).toEqual({ value: '115 cm', determinedDate: '2024-06-01' });
    expect('attributeDbId' in body).toBe(false);
    expect('germplasmDbId' in body).toBe(false);
  });
});

describe('GermplasmAttributesService.deleteAttributeValue', () => {
  it('deletes by attributeValueDbId with no payload beyond the path', async () => {
    const { client, del } = stubClient();
    await new GermplasmAttributesService(client).deleteAttributeValue('av1');
    expect(del).toHaveBeenCalledWith('/brapi/v2/attributevalues/av1');
  });
});
