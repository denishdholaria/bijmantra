import { describe, expect, it, vi } from 'vitest';

import type { ApiClientCore } from '@/lib/api/core/client';
import { ObservationService } from './index';

function stubClient() {
  return { get: vi.fn().mockResolvedValue({ result: { data: [] } }) } as unknown as ApiClientCore;
}

describe('ObservationService.getObservationVariables', () => {
  it('requests the production BrAPI variables endpoint with pagination', async () => {
    const client = stubClient();
    const service = new ObservationService(client);
    const res = await service.getObservationVariables(2, 50);
    expect(client.get).toHaveBeenCalledWith('/brapi/v2/variables?page=2&pageSize=50');
    expect(res).toEqual({ result: { data: [] } });
  });

  it('uses page-first defaults matching the backend contract', async () => {
    const client = stubClient();
    await new ObservationService(client).getObservationVariables();
    expect(client.get).toHaveBeenCalledWith('/brapi/v2/variables?page=0&pageSize=100');
  });
});
