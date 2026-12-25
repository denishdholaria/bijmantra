import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { expect, test, vi } from 'vitest'
import { fieldMeasurements } from '../../data/fieldMeasurements'
import { StandardVariableEditor } from './StandardVariableEditor'

vi.mock('../../data/fieldMeasurements', () => ({
  fieldMeasurements: { standardVariables: vi.fn(), mapFieldTrait: vi.fn() },
}))

test('offers only matching standard units when linking an unmapped field trait', async () => {
  const trait = { id: 'field-height', name: 'Field height', unit: 'cm' }
  const method = { id: 'ruler', name: 'Ruler' }
  vi.mocked(fieldMeasurements.standardVariables).mockResolvedValue([
    { id: 'height-cm', name: 'Height in cm', trait, method, scale: { id: 'cm', name: 'Centimetres', unit: 'cm' } },
    { id: 'height-mm', name: 'Height in mm', trait, method, scale: { id: 'mm', name: 'Millimetres', unit: 'mm' } },
  ])
  vi.mocked(fieldMeasurements.mapFieldTrait).mockResolvedValue(trait)
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(<QueryClientProvider client={client}><StandardVariableEditor traits={[trait]} /></QueryClientProvider>)
  const summary = screen.getByText('Standard observation variables')
  const disclosure = summary.parentElement as HTMLDetailsElement
  disclosure.open = true
  fireEvent(disclosure, new Event('toggle'))
  fireEvent.change(screen.getByLabelText('Unmapped field trait'), { target: { value: trait.id } })
  const picker = screen.getByLabelText('Approved variable')
  expect(await within(picker).findByRole('option', { name: 'Height in cm' })).toBeInTheDocument()
  expect(within(picker).queryByRole('option', { name: 'Height in mm' })).not.toBeInTheDocument()
  fireEvent.change(picker, { target: { value: 'height-cm' } })
  fireEvent.click(screen.getByRole('button', { name: 'Link Variable' }))
  await waitFor(() => expect(fieldMeasurements.mapFieldTrait).toHaveBeenCalledWith(trait.id, 'height-cm'))
})
