import type { ApiClientCore } from '@/lib/api/core/client';
export class LicensingService { constructor(private c: ApiClientCore){} getLicenses(){return this.c.get('/api/v2/licensing');}}
