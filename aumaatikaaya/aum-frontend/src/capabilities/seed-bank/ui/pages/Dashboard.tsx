/**
 * Seed Bank Dashboard
 *
 * Overview of the accession catalog and vault status.
 */

import { useQuery } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Skeleton } from '@/components/ui/skeleton';
import { useAuthStore } from '@/platform/auth/auth';
import { canReadAccessions, canWriteAccessions } from '../../hooks/useAccessionRead';
import { Sprout, Warehouse, Package, FlaskConical, FileText, Handshake, type LucideIcon } from 'lucide-react';
import { vaultRegistry, vaultScope } from '../../data/vaultRegistry';
import { accessionCatalog, accessionCatalogKey } from '../../data/accessionCatalog';

export function Dashboard() {
  const scope = useAuthStore(vaultScope);
  const canRead = useAuthStore(canReadAccessions);
  const canWrite = useAuthStore(canWriteAccessions);
  const vaults = useQuery({
    queryKey: vaultRegistry.key(scope ?? ''),
    queryFn: ({ signal }) => vaultRegistry.list(signal),
    enabled: !!scope,
    retry: false,
  });
  const accessions = useQuery({
    queryKey: [...accessionCatalogKey, 'dashboard-count', scope, canRead],
    queryFn: ({ signal }) => accessionCatalog.list('', 1, 0, null, signal),
    enabled: !!scope && !!canRead,
    retry: false,
  });

  const quickActions = [
    { label: 'Accession Search', path: '/seed-bank/accessions', icon: Sprout, color: 'text-green-600 bg-green-100' },
    { label: 'Research Seed Lots', path: '/seed-bank/lots', icon: Package, color: 'text-amber-700 bg-amber-100' },
    { label: 'Vault Monitoring', path: '/seed-bank/monitoring', icon: Warehouse, color: 'text-blue-600 bg-blue-100' },
    ...(canWrite ? [
      { label: 'Register Accession', path: '/seed-bank/accessions/new', icon: Sprout, color: 'text-green-600 bg-green-100' },
      { label: 'Import Accessions', path: '/seed-bank/accessions/import', icon: FileText, color: 'text-blue-600 bg-blue-100' },
    ] : []),
    { label: 'Viability Test', path: '/seed-bank/viability', icon: FlaskConical, color: 'text-purple-600 bg-purple-100' },
    { label: 'MCPD Exchange', path: '/seed-bank/mcpd', icon: FileText, color: 'text-blue-600 bg-blue-100' },
    { label: 'Germplasm Exchange', path: '/seed-bank/exchange', icon: Handshake, color: 'text-amber-600 bg-amber-100' },
  ];

  return (
    <div className="space-y-6">
      {/* Header */}
      <div>
        <h1 className="text-2xl lg:text-3xl font-bold text-gray-900 dark:text-gray-100">Seed Bank</h1>
        <p className="text-gray-600 dark:text-gray-400 mt-1">Genetic resources preservation and germplasm conservation</p>
      </div>

      {/* Stats Grid */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        <StatCard label="Total Accessions" value={accessions.isSuccess ? accessions.data.pagination.total : undefined} loading={accessions.isLoading} icon={Sprout} color="text-green-600 bg-green-100" />
        <StatCard label="Registered Vaults" value={vaults.isSuccess ? vaults.data.length : undefined} loading={vaults.isLoading} icon={Warehouse} color="text-blue-600 bg-blue-100" />
      </div>
      <p className="text-sm text-muted-foreground">Viability and regeneration counts are unavailable on this dashboard.</p>

      {/* Quick Actions */}
      <Card>
        <CardHeader>
          <CardTitle>Quick Actions</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
            {quickActions.map((action) => (
              <Link
                key={action.path}
                to={action.path}
                className="flex flex-col items-center p-4 rounded-lg border border-gray-200 dark:border-slate-700 hover:border-green-500 dark:hover:border-green-500 hover:bg-green-50 dark:hover:bg-green-900/20 transition-colors"
              >
                <div className={`w-12 h-12 rounded-lg ${action.color} flex items-center justify-center mb-2`}>
                  <action.icon className="h-6 w-6" />
                </div>
                <span className="text-sm font-medium text-gray-700 dark:text-gray-300">{action.label}</span>
              </Link>
            ))}
          </div>
        </CardContent>
      </Card>

    </div>
  );
}

interface StatCardProps {
  label: string;
  value?: number;
  loading: boolean;
  icon: LucideIcon;
  color: string;
}

function StatCard({ label, value, loading, icon: Icon, color }: StatCardProps) {
  return (
    <Card aria-busy={loading}>
      <CardContent className="p-4">
        <div className="flex items-center gap-3">
          <div className={`w-10 h-10 rounded-lg ${color} flex items-center justify-center`}>
            <Icon className="h-5 w-5" />
          </div>
          <div>
            {loading ? (
              <Skeleton className="h-8 w-16" />
            ) : (
              <span className="text-2xl font-bold text-gray-900 dark:text-gray-100">
                {value?.toLocaleString() ?? 'Unavailable'}
              </span>
            )}
            <p className="text-sm text-gray-600 dark:text-gray-400">{label}</p>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

export default Dashboard;
