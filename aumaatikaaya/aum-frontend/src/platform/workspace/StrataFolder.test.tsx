import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { StrataFolder, type StrataItem } from './StrataFolder';

vi.mock('framer-motion', () => ({
  motion: {
    div: ({ children, ...props }: React.HTMLAttributes<HTMLDivElement>) => <div {...props}>{children}</div>,
    button: ({ children, ...props }: React.ButtonHTMLAttributes<HTMLButtonElement>) => (
      <button {...props}>{children}</button>
    ),
  },
}));

vi.mock('@/shared/ui/tooltip', () => ({
  TooltipProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  Tooltip: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  TooltipTrigger: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  TooltipContent: ({ children }: { children: React.ReactNode }) => (
    <span role="tooltip">{children}</span>
  ),
}));

const items: StrataItem[] = [{
  id: 'breeding',
  label: 'Breeding',
  type: 'folder',
  description: 'Programs, trials, studies, locations, crosses and selection workflows.',
}];

describe('StrataFolder launcher mode', () => {
  it('uses compact icon tiles and exposes details as a focusable tooltip', () => {
    const onItemClick = vi.fn();

    render(
      <StrataFolder
        title="Apps"
        items={items}
        onItemClick={onItemClick}
        launcherMode
      />,
    );

    const tile = screen.getByRole('button', { name: 'Breeding' });
    const tooltip = screen.getByRole('tooltip');

    expect(tile).toHaveAccessibleName('Breeding');
    expect(tooltip).toHaveTextContent(items[0].description!);
    expect(tile).toHaveClass('min-h-28', 'items-center');
    expect(screen.queryByRole('heading', { name: 'Apps' })).not.toBeInTheDocument();

    tile.focus();
    expect(tile).toHaveFocus();
  });

  it('keeps descriptions visible in nested folder mode', () => {
    render(
      <StrataFolder
        title="Breeding"
        items={items}
        onItemClick={vi.fn()}
      />,
    );

    expect(screen.getByRole('heading', { name: 'Breeding' })).toBeInTheDocument();
    expect(screen.getByText(items[0].description!)).toBeInTheDocument();
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
  });
});
