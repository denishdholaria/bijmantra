import { create } from 'zustand';

import type { CapabilityAccessContext } from '@/platform/workspace/capabilities';
import { apiClient } from '@/lib/api-client';
import {
  currentCapabilityContextToAccessContext,
  type PlatformCapabilityInstallation,
} from '@/lib/api/system/platform-capabilities';

function createEmptyAccessContext(): CapabilityAccessContext {
  return {
    installedCapabilities: [],
    grantedPermissions: [],
    dataScopes: [],
  };
}

interface CapabilityAccessState {
  organizationId: number | string | null;
  installations: PlatformCapabilityInstallation[];
  accessContext: CapabilityAccessContext;
  isLoading: boolean;
  error: string | null;
  loadForOrganization: (organizationId: number | string) => Promise<void>;
  reset: () => void;
}

let requestId = 0;

export const useCapabilityAccessStore = create<CapabilityAccessState>()((set, get) => ({
  organizationId: null,
  installations: [],
  accessContext: createEmptyAccessContext(),
  isLoading: false,
  error: null,

  loadForOrganization: async (organizationId) => {
    if (get().isLoading && get().organizationId === organizationId) return;
    const request = ++requestId;
    set({ organizationId, isLoading: true, error: null, installations: [], accessContext: createEmptyAccessContext() });

    try {
      const response = await apiClient.platformCapabilityService.getCurrentUserContext();
      if (request !== requestId) return;
      // Local development profiles still carry the numeric organization alias.
      if (typeof organizationId === 'string' && response.organization_id !== organizationId) {
        throw new Error('Membership changed. Sign in again.');
      }
      set({
        organizationId,
        installations: [],
        accessContext: currentCapabilityContextToAccessContext(response),
        isLoading: false,
        error: null,
      });
    } catch (error) {
      if (request !== requestId) return;
      const message = error instanceof Error ? error.message : 'Unable to load capability access state';
      set({
        organizationId,
        installations: [],
        accessContext: createEmptyAccessContext(),
        isLoading: false,
        error: message,
      });
    }
  },

  reset: () => {
    requestId++;
    set({
      organizationId: null,
      installations: [],
      accessContext: createEmptyAccessContext(),
      isLoading: false,
      error: null,
    });
  },
}));
