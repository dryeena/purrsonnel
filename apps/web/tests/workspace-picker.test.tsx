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
  const picker = screen.getByLabelText('Workspace');
  expect(picker).toHaveValue('fwa');
  const name = screen.getByText('FWA', { selector: 'strong' });
  expect(name).toBeVisible();
  expect(name.closest('label')).toContainElement(picker);
  fireEvent.change(picker, { target: { value: 'nyff' } });
  expect(change).toHaveBeenCalledWith('nyff');
  expect(picker).toHaveValue('fwa');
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
