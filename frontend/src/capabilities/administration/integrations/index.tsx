/**
 * Integrations Division — moved from divisions/integrations
 * Ownership: capabilities/administration/integrations
 */

import { Suspense } from 'react';
import { Outlet } from 'react-router-dom';
import { Skeleton } from '@/components/ui/skeleton';

function LoadingFallback() {
  return <Skeleton className="h-64 w-full" />;
}

export default function IntegrationsDivision() {
  return (
    <div className="integrations-division">
      <Suspense fallback={<LoadingFallback />}>
        <Outlet />
      </Suspense>
    </div>
  );
}
