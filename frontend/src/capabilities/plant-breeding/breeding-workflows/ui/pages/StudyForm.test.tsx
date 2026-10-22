/**
 * StudyForm contract tests — recovered Study create workflow.
 *
 * Proves the form speaks the capability-owned StudyService contract:
 * required cell fields, submit gating, mutation success navigation +
 * cache invalidation, and mutation failure rendering.
 */
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';

const { createStudy } = vi.hoisted(() => ({ createStudy: vi.fn() }));
const { listTrialTrials, listTrialLocations, listTrialSeasons } = vi.hoisted(() => ({
  listTrialTrials: vi.fn(),
  listTrialLocations: vi.fn(),
  listTrialSeasons: vi.fn(),
}));

vi.mock('@/capabilities/plant-breeding/breeding-workflows', () => ({
  studyService: { createStudy },
}));

vi.mock('@/capabilities/plant-breeding/trials/data/trialRecords', () => ({
  listTrialTrials,
  listTrialLocations,
  listTrialSeasons,
}));

const navigate = vi.fn();
vi.mock('react-router-dom', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react-router-dom')>();
  return { ...actual, useNavigate: () => navigate };
});

import { StudyForm } from './StudyForm';

const TRIAL = { publicId: 'trial-uuid-1', code: 'T24', name: 'Drought trial 2024' };
const LOCATION = { publicId: 'location-uuid-1', code: 'HYD', name: 'Hyderabad Station' };
const SEASON = { publicId: 'season-uuid-1', code: 'K24', name: 'Kharif 2024' };

function renderForm() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return { queryClient, ...render(
    <MemoryRouter>
      <QueryClientProvider client={queryClient}>
        <StudyForm />
      </QueryClientProvider>
    </MemoryRouter>,
  ) };
}

async function pickOption(placeholder: string, optionText: string) {
  fireEvent.click(screen.getByText(placeholder));
  fireEvent.click(await screen.findByRole('option', { name: optionText }));
}

async function fillRequiredFields() {
  fireEvent.change(screen.getByLabelText(/Study Code/), { target: { value: 'ST24-HYD' } });
  fireEvent.change(screen.getByLabelText(/Study Name/), { target: { value: 'Hyderabad kharif study' } });
  await pickOption('Select trial', `${TRIAL.code} — ${TRIAL.name}`);
  await pickOption('Select location', `${LOCATION.code} — ${LOCATION.name}`);
  await pickOption('Select season', `${SEASON.code} — ${SEASON.name}`);
}

describe('StudyForm', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    navigate.mockReset();
    createStudy.mockReset();
    listTrialTrials.mockResolvedValue({ data: [TRIAL], pagination: { page: 1, pageSize: 100, total: 1 } });
    listTrialLocations.mockResolvedValue({ data: [LOCATION], pagination: { page: 1, pageSize: 100, total: 1 } });
    listTrialSeasons.mockResolvedValue({ data: [SEASON], pagination: { page: 1, pageSize: 100, total: 1 } });
  });

  it('renders the cell-contract fields and gates submit on the required set', async () => {
    renderForm();

    expect(await screen.findByText('Create New Study')).toBeInTheDocument();
    expect(screen.getByLabelText(/Study Code/)).toBeInTheDocument();
    expect(screen.getByLabelText(/Study Name/)).toBeInTheDocument();
    expect(screen.getByLabelText('Trial UUID')).toBeInTheDocument();
    expect(screen.getByLabelText('Location UUID')).toBeInTheDocument();
    expect(screen.getByLabelText('Season UUID')).toBeInTheDocument();
    expect(screen.getByLabelText(/Study Type/)).toBeInTheDocument();
    expect(screen.getByLabelText(/Description/)).toBeInTheDocument();
    expect(screen.getByLabelText(/Layout Refs/)).toBeInTheDocument();

    const submit = screen.getByRole('button', { name: 'Create Study' });
    expect(submit).toBeDisabled();

    await fillRequiredFields();
    await waitFor(() => expect(submit).toBeEnabled());
  });

  it('submits the cell register payload and navigates to the created study on success', async () => {
    createStudy.mockResolvedValue({ studyDbId: 'study-uuid-1', code: 'ST24-HYD', replayed: false });
    const { queryClient } = renderForm();
    const invalidateQueries = vi.spyOn(queryClient, 'invalidateQueries');

    await fillRequiredFields();
    fireEvent.click(screen.getByRole('button', { name: 'Create Study' }));

    await waitFor(() => expect(createStudy).toHaveBeenCalledTimes(1));
    expect(createStudy).toHaveBeenCalledWith({
      code: 'ST24-HYD',
      studyName: 'Hyderabad kharif study',
      trialDbId: TRIAL.publicId,
      locationDbId: LOCATION.publicId,
      seasonDbId: SEASON.publicId,
      studyType: undefined,
      studyDescription: undefined,
      layoutRefs: undefined,
    });
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/studies/study-uuid-1'));
    expect(invalidateQueries).toHaveBeenCalledWith({ queryKey: ['studies'] });
  });

  it('shows the mutation error and does not navigate on failure', async () => {
    createStudy.mockRejectedValue(new Error('duplicate code'));
    renderForm();

    await fillRequiredFields();
    fireEvent.click(screen.getByRole('button', { name: 'Create Study' }));

    expect(await screen.findByText(/duplicate code/)).toBeInTheDocument();
    expect(navigate).not.toHaveBeenCalledWith(expect.stringMatching('/studies/'));
  });
});
