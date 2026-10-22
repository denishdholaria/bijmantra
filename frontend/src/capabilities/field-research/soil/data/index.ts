
import type { ApiClientCore } from '@/lib/api/core/client';
export class SoilService { constructor(private client: ApiClientCore) {} getTests() { return this.client.get('/api/v2/soil/tests'); } }
