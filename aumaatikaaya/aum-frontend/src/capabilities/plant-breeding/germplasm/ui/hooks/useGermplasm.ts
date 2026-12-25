/**
 * Germplasm UI hooks — capability-scoped view models.
 * Ownership: capabilities/germplasm/ui/hooks
 */

import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { apiClient } from '@/lib/api-client';

export function useGermplasmList(page = 0, pageSize = 20, search?: string) {
  return useQuery({
    queryKey: ['germplasm', page, search],
    queryFn: () => apiClient.germplasmService.getGermplasm(page, pageSize, search),
  });
}

export function useGermplasmDetail(germplasmDbId: string | undefined) {
  return useQuery({
    queryKey: ['germplasm', germplasmDbId],
    queryFn: () => apiClient.germplasmService.getGermplasmById(germplasmDbId!),
    enabled: !!germplasmDbId,
  });
}

export function useDeleteGermplasm() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => apiClient.germplasmService.deleteGermplasm(id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['germplasm'] });
    },
  });
}
