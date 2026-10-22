/**
 * Germplasm application layer — use-case orchestration.
 *
 * Ownership: capabilities/germplasm/application
 *
 * Keep this layer thin. It coordinates UI hooks, data services and
 * navigation for germplasm workflows. Domain rules stay in domain/.
 * No cross-capability imports except via public boundaries.
 */

import { useNavigate } from 'react-router-dom';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { apiClient } from '@/lib/api-client';
import type { Germplasm } from '../domain/types';

export function useCreateGermplasm() {
  const navigate = useNavigate();
  const qc = useQueryClient();
  return {
    create: async (data: Partial<Germplasm>) => {
      const res = await apiClient.germplasmService.createGermplasm(data);
      qc.invalidateQueries({ queryKey: ['germplasm'] });
      toast.success('Germplasm created');
      navigate('/germplasm');
      return res;
    },
  };
}

export function useGermplasmComparisonWorkflow() {
  const compare = async (germplasmIds: string[], traitIds: string[] = []) => {
    return apiClient.germplasmComparisonService.compare(germplasmIds, traitIds);
  };
  return { compare };
}
