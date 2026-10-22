/**
 * SelectionForm navigation-context tests — frozen precedence:
 * explicit user input > navigation-provided context > default/empty value.
 */
import { describe, it, expect } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { SelectionForm } from './SelectionForm';

const SUBJECT = '01a08fef-675a-77f3-a9d3-e0062e04a9e4';

function renderAt(entry: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[entry]}>
        <SelectionForm />
      </MemoryRouter>
    </QueryClientProvider>
  );
}

describe('SelectionForm navigation context', () => {
  it('prefills subject from ?subject= on mount', () => {
    renderAt(`/selections/new?subject=${SUBJECT}`);
    const input = screen.getByLabelText(/Subject UUID/i) as HTMLInputElement;
    expect(input.value).toBe(SUBJECT);
    expect(screen.getByText(/carried from navigation/i)).toBeInTheDocument();
  });

  it('user edits win over carried context and are never overwritten', () => {
    renderAt(`/selections/new?subject=${SUBJECT}`);
    const input = screen.getByLabelText(/Subject UUID/i) as HTMLInputElement;
    expect(input.value).toBe(SUBJECT);
    fireEvent.change(input, { target: { value: '01999999-0000-7000-8000-000000000001' } });
    expect(input.value).toBe('01999999-0000-7000-8000-000000000001');
  });

  it('starts empty without navigation context', () => {
    renderAt('/selections/new');
    const input = screen.getByLabelText(/Subject UUID/i) as HTMLInputElement;
    expect(input.value).toBe('');
    expect(screen.queryByText(/carried from navigation/i)).not.toBeInTheDocument();
  });

  it('passes invalid carried values through to field validation untouched', () => {
    renderAt('/selections/new?subject=not-a-uuid!!');
    const input = screen.getByLabelText(/Subject UUID/i) as HTMLInputElement;
    // Not sanitized at init: the frozen contract validation owns rejection.
    expect(input.value).toBe('not-a-uuid!!');
  });
});
