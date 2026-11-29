import { fireEvent, render, screen } from '@testing-library/preact';
import { expect, it, vi } from 'vitest';

import { WorkspacePicker } from '../src/components/workspace-picker';

it('shows available workspaces and reports the chosen workspace', () => {
  const change = vi.fn();
  render(
    <WorkspacePicker
      value="fwa"
      onChange={change}
      workspaces={[
        { id: 'fwa', name: 'FWA', role: 'hr' },
        { id: 'nyff', name: 'NYFF', role: 'member' },
      ]}
    />,
  );
  expect(screen.getByLabelText('Workspace')).toHaveValue('fwa');
  fireEvent.change(screen.getByLabelText('Workspace'), { target: { value: 'nyff' } });
  expect(change).toHaveBeenCalledWith('nyff');
});

it('disables selection while access is being checked', () => {
  render(
    <WorkspacePicker
      value="fwa"
      onChange={() => {}}
      disabled
      workspaces={[{ id: 'fwa', name: 'FWA', role: 'hr' }]}
    />,
  );
  expect(screen.getByLabelText('Workspace')).toBeDisabled();
});
