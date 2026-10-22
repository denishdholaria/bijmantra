import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore';

import { SeedlotApiError } from '@/capabilities/seed-operations/data/seedlotAdjustments';

import { SeedLotAdjustmentPanel } from './SeedLotAdjustmentPanel';

const { createSeedLotAdjustment } = vi.hoisted(() => ({
  createSeedLotAdjustment: vi.fn(),
}));

vi.mock('@/capabilities/seed-operations/data/seedlotAdjustments', () => ({
  createSeedLotAdjustment,
  isRetryableSeedlotError: () => false,
  SeedlotApiError: class extends Error {
    code: string;
    status: number;
    constructor(code: string, message: string, status: number) {
      super(message);
      this.code = code;
      this.status = status;
    }
  },
}));

vi.mock('@/shared/lib/uuid', () => ({
  generateUuid7: vi.fn(() => '018f5f31-a61b-7cc2-9f6e-6f7a8d000001'),
  generateIdempotencyKey: vi.fn(() => 'seedlot-adjust-018f5f31-a61b-7cc2-9f6e-6f7a8d000002'),
}));

vi.mock('sonner', () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

function renderPanel() {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });

  return render(
    <QueryClientProvider client={queryClient}>
      <SeedLotAdjustmentPanel
        seedLotDbId="seedlot_IR64_0001"
        seedLotName="IR64"
        unit="g"
      />
    </QueryClientProvider>,
  );
}

describe('SeedLotAdjustmentPanel', () => {
  beforeEach(() => {
    useCapabilityAccessStore.setState({
      organizationId: 7,
      accessContext: {
        installedCapabilities: ['seedops_commercialization.seed_lot_traceability'],
        grantedPermissions: ['seedops.seed_lots.adjust'],
        dataScopes: ['organization', 'lot'],
      },
      isLoading: false,
      error: null,
      installations: [],
      loadForOrganization: vi.fn(),
      reset: vi.fn(),
    });
    createSeedLotAdjustment.mockReset();
  });

  it('renders the guarded adjustment form when the capability is available', () => {
    renderPanel();

    expect(screen.getByText('Adjust Inventory')).toBeInTheDocument();
    expect(screen.getByLabelText('Quantity')).toBeInTheDocument();
    expect(screen.getByText('Record adjustment')).toBeInTheDocument();
  });

  it('submits the frozen contract payload and shows the recorded public id', async () => {
    createSeedLotAdjustment.mockResolvedValue({
      publicId: '018f5f31-a61b-7cc2-9f6e-6f7a8d000001',
      seedLotDbId: 'seedlot_IR64_0001',
      quantityScaled: 5_000_000,
      unit: 'g',
      adjustmentType: 'increase',
      sequence: 1,
      replayed: false,
    });

    renderPanel();

    fireEvent.change(screen.getByLabelText('Quantity'), { target: { value: '5' } });
    fireEvent.change(screen.getByLabelText('Reason'), {
      target: { value: 'Cycle count correction after warehouse recount' },
    });
    fireEvent.click(screen.getByText('Record adjustment'));

    await waitFor(() => {
      expect(createSeedLotAdjustment).toHaveBeenCalledWith({
        seedLotDbId: 'seedlot_IR64_0001',
        quantityDecimal: '5',
        unit: 'g',
        adjustmentType: 'increase',
        reason: 'Cycle count correction after warehouse recount',
      });
    });

    expect(await screen.findByText(/Public ID 018f5f31-a61b-7cc2-9f6e-6f7a8d000001/)).toBeInTheDocument();
    expect(screen.getByText(/sequence 1/)).toBeInTheDocument();
  });

  it('shows the denial code and a retry affordance on failure', async () => {
    createSeedLotAdjustment.mockRejectedValue(
      new SeedlotApiError(
        'event_backlog_exceeded',
        'event delivery backlog bound exceeded',
        503,
      ),
    );

    renderPanel();

    fireEvent.change(screen.getByLabelText('Quantity'), { target: { value: '5' } });
    fireEvent.change(screen.getByLabelText('Reason'), {
      target: { value: 'Warehouse recount' },
    });
    fireEvent.click(screen.getByText('Record adjustment'));

    expect(await screen.findByText(/Event delivery is behind schedule/)).toBeInTheDocument();
    expect(screen.getByText(/denial code: event_backlog_exceeded/)).toBeInTheDocument();
    expect(screen.getByText('Retry')).toBeInTheDocument();
  });

  it('hides the workflow when the capability is not installed', () => {
    useCapabilityAccessStore.setState({
      organizationId: 7,
      accessContext: {
        installedCapabilities: [],
        grantedPermissions: [],
        dataScopes: ['organization'],
      },
      isLoading: false,
      error: null,
      installations: [],
      loadForOrganization: vi.fn(),
      reset: vi.fn(),
    });

    renderPanel();

    expect(screen.getByText('Capability not installed')).toBeInTheDocument();
    expect(screen.queryByText('Record adjustment')).not.toBeInTheDocument();
  });
});
