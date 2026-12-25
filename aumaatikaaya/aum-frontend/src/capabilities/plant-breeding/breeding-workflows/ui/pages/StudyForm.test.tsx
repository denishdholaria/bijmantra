import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MemoryRouter } from 'react-router-dom'
import { StudyForm } from './StudyForm'

const { createStudy, listReferences, navigate } = vi.hoisted(() => ({
  createStudy: vi.fn(), listReferences: vi.fn(), navigate: vi.fn(),
}))
vi.mock('../../data/studyService', () => ({ studyService: { createStudy, listReferences } }))
vi.mock('react-router-dom', async importOriginal => ({
  ...await importOriginal<typeof import('react-router-dom')>(), useNavigate: () => navigate,
}))

function renderForm(url = '/studies/new') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(<MemoryRouter initialEntries={[url]}>
    <QueryClientProvider client={client}><StudyForm /></QueryClientProvider>
  </MemoryRouter>)
}

function fillStudy() {
  fireEvent.change(screen.getByLabelText('Study Code'), { target: { value: 'WEST-1' } })
  fireEvent.change(screen.getByLabelText('Study Name'), { target: { value: 'West field' } })
}

describe('StudyForm', () => {
  beforeEach(() => {
    vi.resetAllMocks()
    listReferences.mockImplementation(async resource => resource === 'trials'
      ? [{ trialDbId: 'trial-1', trialName: 'Yield trial' }]
      : [])
  })

  it('selects the linked trial and saves with optional location and season omitted', async () => {
    createStudy.mockResolvedValue({ studyDbId: 'study-1' })
    renderForm('/studies/new?trialId=trial-1')
    await waitFor(() => expect(screen.getByLabelText('Trial')).toHaveValue('trial-1'))
    fillStudy()
    fireEvent.click(screen.getByRole('button', { name: 'Create Study' }))
    await waitFor(() => expect(createStudy).toHaveBeenCalledTimes(1))
    expect(createStudy.mock.calls[0][0]).toMatchObject({
      code: 'WEST-1', studyName: 'West field', trialDbId: 'trial-1', locationDbId: '', seasonDbId: '',
    })
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/studies/study-1'))
  })

  it('requires a trial available to the current organization', async () => {
    renderForm('/studies/new?trialId=foreign')
    expect(await screen.findByRole('alert')).toHaveTextContent('Choose a trial from your organization')
    expect(screen.getByRole('button', { name: 'Create Study' })).toBeDisabled()
  })

  it('keeps the form and shows the server response when saving fails', async () => {
    createStudy.mockRejectedValue(new Error('Study code already exists'))
    renderForm('/studies/new?trialId=trial-1')
    await waitFor(() => expect(screen.getByLabelText('Trial')).toHaveValue('trial-1'))
    fillStudy()
    fireEvent.click(screen.getByRole('button', { name: 'Create Study' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Study code already exists')
    expect(screen.getByLabelText('Study Name')).toHaveValue('West field')
    expect(navigate).not.toHaveBeenCalled()
  })
})
