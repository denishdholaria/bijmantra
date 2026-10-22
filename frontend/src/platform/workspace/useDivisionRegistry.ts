/**
 * Division Registry Hook — moved from framework/registry
 * Ownership: platform/workspace
 */

import { useMemo } from 'react';
import { divisions, getDivision, getNavigableDivisions } from './divisions';
import type { Division } from './types';
import { useFeatureFlags } from '@/app/composition/useFeatureFlags';

export function useDivisionRegistry() {
  const { enabledFlags, isEnabled } = useFeatureFlags();
  
  const navigableDivisions = useMemo(() => {
    return getNavigableDivisions(enabledFlags);
  }, [enabledFlags]);

  // Get active divisions (status = 'active') — restored from the original
  // framework/registry hook; consumers like shellRouteVisitRecorder rely on it.
  const activeDivisions = useMemo(() => {
    return navigableDivisions.filter(d => d.status === 'active');
  }, [navigableDivisions]);

  const isDivisionAccessible = (divisionId: string): boolean => {
    const division = getDivision(divisionId);
    if (!division) return false;
    return navigableDivisions.some(d => d.id === divisionId);
  };

  return {
    divisions,
    navigableDivisions,
    activeDivisions,
    getDivision,
    isDivisionAccessible,
    getNavigableDivisions: () => navigableDivisions,
  };
}
