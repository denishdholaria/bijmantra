import type { ApiClientCore } from '@/lib/api/core/client';
export class SeedLotService { constructor(private c: ApiClientCore){} getLots(){return this.c.get('/brapi/v2/seedlots');}}

export * from './seedOperationsService';
