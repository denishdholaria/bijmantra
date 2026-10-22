/**
 * App providers — composition of cross-cutting providers.
 * Ownership: app/providers
 */

import { QueryClientProvider } from '@tanstack/react-query';
import { queryClient } from '@/shared/lib/query-client';
import { SyncProvider } from '@/platform/sync';
import { NotificationProvider } from '@/components/notifications/NotificationSystem';
import { Toaster } from '@/components/ui/sonner';
import type { ReactNode } from 'react';

export function AppProviders({ children }: { children: ReactNode }) {
  return (
    <QueryClientProvider client={queryClient}>
      <NotificationProvider>
        <SyncProvider>
          {children}
          <Toaster richColors position="top-right" />
        </SyncProvider>
      </NotificationProvider>
    </QueryClientProvider>
  );
}
