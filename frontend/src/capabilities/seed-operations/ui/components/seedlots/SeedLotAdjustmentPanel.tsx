import { useRef, useState } from 'react';
import { useForm } from 'react-hook-form';
import { useMutation, useQueryClient } from '@tanstack/react-query';

import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { toast } from 'sonner';

import {
  SeedlotApiError,
  createSeedLotAdjustment,
  isRetryableSeedlotError,
  type SeedLotAdjustment,
  type SeedLotAdjustmentType,
  type SeedLotAdjustmentUnit,
} from '@/capabilities/seed-operations/data/seedlotAdjustments';

const CAPABILITY_ID = 'seedops_commercialization.seed_lot_traceability';
const REQUIRED_PERMISSION = 'seedops.seed_lots.adjust';
const REQUIRED_DATA_SCOPES = ['organization', 'lot'] as const;

const ADJUSTMENT_TYPES: SeedLotAdjustmentType[] = [
  'increase',
  'decrease',
  'correction',
  'reservation',
  'release',
];

const ADJUSTMENT_UNITS: SeedLotAdjustmentUnit[] = ['g', 'kg', 'seed'];

interface AdjustmentFormData {
  adjustmentType: SeedLotAdjustmentType;
  quantity: string;
  unit: SeedLotAdjustmentUnit;
  reason: string;
}

function formatApiError(error: unknown): string {
  if (error instanceof SeedlotApiError) {
    switch (error.code) {
      case 'idempotency_conflict':
        return 'This adjustment was already recorded with a different payload for the same idempotency key.';
      case 'event_backlog_exceeded':
        return 'Event delivery is behind schedule. The write path is temporarily closed; retry shortly.';
      case 'invalid_input':
        return 'The adjustment payload is not valid.';
      case 'unauthorized':
        return 'Your session is not authorized for this operation.';
      default:
        return error.message;
    }
  }

  return error instanceof Error ? error.message : 'Failed to record the seed lot adjustment.';
}

function getAccessGaps(
  installedCapabilities: string[],
  grantedPermissions: string[],
  dataScopes: string[],
): { missingPermissions: string[]; missingDataScopes: string[]; capabilityInstalled: boolean } {
  const capabilityInstalled = installedCapabilities.includes(CAPABILITY_ID);

  return {
    capabilityInstalled,
    missingPermissions: capabilityInstalled && grantedPermissions.includes(REQUIRED_PERMISSION)
      ? []
      : [REQUIRED_PERMISSION],
    missingDataScopes: REQUIRED_DATA_SCOPES.filter((scope) => !dataScopes.includes(scope)),
  };
}

export function SeedLotAdjustmentPanel({
  seedLotDbId,
  seedLotName,
  unit,
}: {
  seedLotDbId: string;
  seedLotName?: string;
  unit?: string;
}) {
  const queryClient = useQueryClient();
  const accessContext = useCapabilityAccessStore((state) => state.accessContext);
  const isLoadingAccess = useCapabilityAccessStore((state) => state.isLoading);
  const accessError = useCapabilityAccessStore((state) => state.error);
  const [success, setSuccess] = useState<SeedLotAdjustment | null>(null);
  const lastSubmitted = useRef<AdjustmentFormData | null>(null);

  const { register, handleSubmit, reset, setError, watch, setValue, formState: { errors } } = useForm<AdjustmentFormData>({
    defaultValues: {
      adjustmentType: 'increase',
      quantity: '',
      unit: (unit as SeedLotAdjustmentUnit) || 'g',
      reason: '',
    },
  });

  const adjustmentMutation = useMutation({
    mutationFn: async (data: AdjustmentFormData) =>
      createSeedLotAdjustment({
        seedLotDbId,
        quantityDecimal: data.quantity,
        unit: data.unit,
        adjustmentType: data.adjustmentType,
        reason: data.reason.trim(),
      }),
    retry: (failureCount, error) => isRetryableSeedlotError(error) && failureCount < 2,
    retryDelay: 500,
    onSuccess: (response) => {
      setSuccess(response);
      toast.success(
        response.replayed
          ? `Adjustment replayed: ${response.publicId}`
          : `Seed lot adjustment recorded: ${response.publicId}`,
      );
      queryClient.invalidateQueries({ queryKey: ['seedlot', seedLotDbId] });
      queryClient.invalidateQueries({ queryKey: ['seedlot-transactions', seedLotDbId] });
      queryClient.invalidateQueries({ queryKey: ['seedlots'] });
      lastSubmitted.current = null;
      reset({
        adjustmentType: 'increase',
        quantity: '',
        unit: (unit as SeedLotAdjustmentUnit) || 'g',
        reason: '',
      });
    },
    onError: (error) => {
      toast.error(formatApiError(error));
    },
  });

  const accessGaps = getAccessGaps(
    accessContext.installedCapabilities,
    accessContext.grantedPermissions,
    accessContext.dataScopes ?? [],
  );

  if (isLoadingAccess) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Adjust Inventory</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          <Skeleton className="h-12 w-full" />
          <Skeleton className="h-12 w-full" />
          <Skeleton className="h-20 w-full" />
        </CardContent>
      </Card>
    );
  }

  if (accessError) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Adjust Inventory</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2">
          <p className="text-sm text-muted-foreground">{accessError}</p>
        </CardContent>
      </Card>
    );
  }

  if (!accessGaps.capabilityInstalled || accessGaps.missingPermissions.length > 0 || accessGaps.missingDataScopes.length > 0) {
    return (
      <Card className="border-dashed">
        <CardHeader>
          <CardTitle>Adjust Inventory</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          <p className="text-sm text-muted-foreground">
            The guarded seed lot adjustment workflow is hidden until the capability, permission, and data scope are available for this organization.
          </p>
          <div className="flex flex-wrap gap-2">
            {!accessGaps.capabilityInstalled && <Badge variant="secondary">Capability not installed</Badge>}
            {accessGaps.missingPermissions.map((permission) => (
              <Badge key={permission} variant="outline">{permission}</Badge>
            ))}
            {accessGaps.missingDataScopes.map((scope) => (
              <Badge key={scope} variant="outline">{scope}</Badge>
            ))}
          </div>
        </CardContent>
      </Card>
    );
  }

  const selectedType = watch('adjustmentType');

  return (
    <Card className="border-primary/30">
      <CardHeader>
        <CardTitle>Adjust Inventory</CardTitle>
        <p className="text-sm text-muted-foreground">
          Record a guarded seed lot adjustment for {seedLotName || seedLotDbId}. The write path commits the ledger, audit, and outbox in one transaction.
        </p>
      </CardHeader>
      <CardContent className="space-y-5">
        <form
          className="space-y-5"
          onSubmit={handleSubmit((data) => {
            if (data.reason.trim().length === 0) {
              setError('reason', { type: 'validate', message: 'Reason is required.' });
              return;
            }
            lastSubmitted.current = data;
            adjustmentMutation.mutate(data);
          })}
        >
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <div className="space-y-2">
              <Label htmlFor={`seed-lot-adjustment-type-${seedLotDbId}`}>Adjustment Type</Label>
              <Select
                value={watch('adjustmentType')}
                onValueChange={(value) => setValue('adjustmentType', value as SeedLotAdjustmentType)}
              >
                <SelectTrigger id={`seed-lot-adjustment-type-${seedLotDbId}`}>
                  <SelectValue placeholder="Choose adjustment type" />
                </SelectTrigger>
                <SelectContent>
                  {ADJUSTMENT_TYPES.map((type) => (
                    <SelectItem key={type} value={type}>{type}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-2">
              <Label htmlFor={`seed-lot-adjustment-unit-${seedLotDbId}`}>Unit</Label>
              <Select
                value={watch('unit')}
                onValueChange={(value) => setValue('unit', value as SeedLotAdjustmentUnit)}
              >
                <SelectTrigger id={`seed-lot-adjustment-unit-${seedLotDbId}`}>
                  <SelectValue placeholder="Choose unit" />
                </SelectTrigger>
                <SelectContent>
                  {ADJUSTMENT_UNITS.map((item) => (
                    <SelectItem key={item} value={item}>{item}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-2">
              <Label htmlFor={`seed-lot-adjustment-quantity-${seedLotDbId}`}>Quantity</Label>
              <Input
                id={`seed-lot-adjustment-quantity-${seedLotDbId}`}
                type="number"
                step="0.000001"
                placeholder={selectedType === 'decrease' ? '-12.5' : '12.5'}
                {...register('quantity', { required: 'Quantity is required.' })}
              />
              {errors.quantity && <p className="text-sm text-red-600">{errors.quantity.message}</p>}
            </div>
          </div>

          <div className="space-y-2">
            <Label htmlFor={`seed-lot-adjustment-reason-${seedLotDbId}`}>Reason</Label>
            <Textarea
              id={`seed-lot-adjustment-reason-${seedLotDbId}`}
              rows={3}
              placeholder="Cycle count correction, damaged packaging, reservation release..."
              {...register('reason', { required: 'Reason is required.' })}
            />
            {errors.reason && <p className="text-sm text-red-600">{errors.reason.message}</p>}
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <Button type="submit" disabled={adjustmentMutation.isPending}>
              {adjustmentMutation.isPending ? 'Recording adjustment...' : 'Record adjustment'}
            </Button>
            {adjustmentMutation.isError && lastSubmitted.current && (
              <Button
                type="button"
                variant="outline"
                onClick={() => adjustmentMutation.mutate(lastSubmitted.current as AdjustmentFormData)}
              >
                Retry
              </Button>
            )}
            <span className="text-xs uppercase tracking-[0.22em] text-muted-foreground">
              Requires {REQUIRED_PERMISSION} and {REQUIRED_DATA_SCOPES.join(', ')} scope
            </span>
          </div>
        </form>

        {adjustmentMutation.isError && (
          <div className="rounded-lg border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-900/40 dark:bg-red-950/40 dark:text-red-100">
            <p className="font-medium">{formatApiError(adjustmentMutation.error)}</p>
            {adjustmentMutation.error instanceof SeedlotApiError && (
              <p className="mt-1 text-xs tracking-wide">denial code: {adjustmentMutation.error.code}</p>
            )}
          </div>
        )}

        {success && (
          <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-emerald-900 dark:border-emerald-900/40 dark:bg-emerald-950/40 dark:text-emerald-100">
            <div className="flex flex-wrap items-center gap-2">
              <Badge className="bg-emerald-600 text-white">Recorded</Badge>
              <span className="font-medium">Public ID {success.publicId}</span>
              <Badge variant="outline">sequence {success.sequence}</Badge>
              {success.replayed && <Badge variant="secondary">Replayed</Badge>}
            </div>
            <p className="mt-2 text-sm">
              Ledger, audit, and outbox event committed in one transaction for {success.seedLotDbId}.
            </p>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
