import type { ApiClientCore } from '@/lib/api/core/client';
export class AdminService { constructor(private c: ApiClientCore){} getUsers(){return this.c.get('/api/v2/admin/users');}}
