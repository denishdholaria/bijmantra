import type { ApiClientCore } from '@/lib/api/core/client';
export class SimulationService { constructor(private c: ApiClientCore){} run(){return this.c.get('/api/v2/simulation/run');}}
