import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { CopyButton } from './copy-button';

describe('CopyButton', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it('writes the exact canonical value, byte-identical', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });

    const uuid = '01a08fef-675a-77f3-a9d3-e0062e04a9e4';
    render(<CopyButton value={uuid} label="public ID" />);
    fireEvent.click(screen.getByRole('button', { name: /copy public id/i }));

    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    expect(writeText).toHaveBeenCalledWith(uuid);
    expect(screen.getByRole('button', { name: /copied/i })).toBeInTheDocument();
  });

  it('preserves codes with colons, dots, and mixed case exactly', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });

    render(<CopyButton value="TRV-T:2024.01_A" />);
    fireEvent.click(screen.getByRole('button', { name: /copy value/i }));

    await waitFor(() => expect(writeText).toHaveBeenCalledWith('TRV-T:2024.01_A'));
  });

  it('fails closed without marking copied when the clipboard throws', async () => {
    const writeText = vi.fn().mockRejectedValue(new Error('denied'));
    Object.assign(navigator, { clipboard: { writeText } });

    render(<CopyButton value="abc" />);
    fireEvent.click(screen.getByRole('button', { name: /copy value/i }));

    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole('button', { name: /copied/i })).not.toBeInTheDocument();
  });
});
