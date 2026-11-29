import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { WorkspaceTransfer } from '../src/features/workspaces/transfer-page';
import { AuthContext } from '../src/lib/auth';
import { setWorkspace } from '../src/services/api-client';
import type { Identity } from '../src/types/api';

const identity: Identity = {
  user: { id: 'hr', display_name: 'HR' },
  workspace_id: 'target',
  grants: [{ permission: 'workspace.roles.manage', scope_type: 'global', scope_id: null }],
  dev_mode: false,
  identities: [],
  csrf_token: 'csrf',
};

afterEach(() => {
  setWorkspace('');
  vi.unstubAllGlobals();
});

it('copies a policy, maps a schedule, and shares the same person', async () => {
  const fetcher = vi.fn().mockImplementation((path: string, init: RequestInit) => {
    if (init.method === 'POST') {
      const data = path.endsWith('/schedules/copy')
        ? { shifts: 1, assignments: 1, skipped_assignments: 1 }
        : path.endsWith('/people/share')
          ? { added: true }
          : { id: 'copied' };
      return Promise.resolve(new Response(JSON.stringify(data)));
    }
    if (path.endsWith('/workspaces'))
      return Promise.resolve(
        new Response(
          JSON.stringify([
            { id: 'target', name: 'NYFF', role: 'hr' },
            { id: 'source', name: 'FWA', role: 'hr' },
          ]),
        ),
      );
    if (path.endsWith('/workspaces/target/events'))
      return Promise.resolve(
        new Response(
          JSON.stringify([
            {
              id: 'target-event',
              name: 'NYFF Event',
              year: 2027,
              starts_at: '2027-01-10T00:00:00Z',
              active: true,
            },
          ]),
        ),
      );
    if (path.endsWith('/workspaces/source/events'))
      return Promise.resolve(
        new Response(
          JSON.stringify([
            {
              id: 'source-event',
              name: 'FWA Event',
              year: 2027,
              starts_at: '2027-01-01T00:00:00Z',
              active: false,
            },
          ]),
        ),
      );
    if (path.endsWith('/organization/tree'))
      return Promise.resolve(
        new Response(JSON.stringify({ departments: [{ id: 'target-dept', name: 'Gaming' }] })),
      );
    if (path.endsWith('/terms'))
      return Promise.resolve(
        new Response(
          JSON.stringify([
            {
              id: 'policy',
              title: 'Safety policy',
              versions: [{ id: 'version', version_number: 2, published_at: '2026-01-01' }],
            },
          ]),
        ),
      );
    if (path.includes('/schedules?'))
      return Promise.resolve(
        new Response(
          JSON.stringify([{ department_id: 'source-dept', department: 'Registration' }]),
        ),
      );
    if (path.includes('/users?'))
      return Promise.resolve(
        new Response(JSON.stringify({ items: [{ id: 'person', display_name: 'Aster' }] })),
      );
    return Promise.resolve(new Response('{}'));
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <WorkspaceTransfer />
    </AuthContext.Provider>,
  );
  expect(await screen.findByRole('option', { name: 'FWA' })).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('From workspace'), { target: { value: 'source' } });
  expect(await screen.findByRole('option', { name: 'Safety policy' })).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Policy'), { target: { value: 'policy' } });
  fireEvent.click(screen.getByRole('button', { name: 'Copy policy' }));
  expect(await screen.findByText('Policy copied as an unpublished draft.')).toBeVisible();
  fireEvent.change(screen.getByLabelText('Source event'), { target: { value: 'source-event' } });
  fireEvent.change(screen.getByLabelText('Destination event'), {
    target: { value: 'target-event' },
  });
  fireEvent.change(await screen.findByLabelText('Destination for Registration'), {
    target: { value: 'target-dept' },
  });
  fireEvent.click(screen.getByLabelText('Align shift times with the destination event start'));
  fireEvent.click(screen.getByRole('button', { name: 'Copy schedule' }));
  expect(await screen.findByText(/Copied 1 shifts and 1 assignments/)).toBeVisible();
  const scheduleCall = fetcher.mock.calls.find(([path]) => path.endsWith('/schedules/copy'));
  if (!scheduleCall) throw new Error('The schedule copy request was not sent');
  expect(JSON.parse(scheduleCall[1].body)).toMatchObject({
    source_event_id: 'source-event',
    target_event_id: 'target-event',
    department_map: { 'source-dept': 'target-dept' },
    offset_seconds: 9 * 24 * 60 * 60,
  });
  fireEvent.input(screen.getByLabelText('Search people'), { target: { value: 'Ast' } });
  fireEvent.change(await screen.findByLabelText('Person'), { target: { value: 'person' } });
  await waitFor(() => expect(screen.getByRole('option', { name: 'Aster' })).toBeInTheDocument());
  fireEvent.change(screen.getByLabelText('Person'), { target: { value: 'person' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add to workspace' }));
  expect(await screen.findByText(/Person added to this workspace/)).toBeVisible();
  const shareCall = fetcher.mock.calls.find(([path]) => path.endsWith('/people/share'));
  if (!shareCall) throw new Error('The person share request was not sent');
  expect(JSON.parse(shareCall[1].body)).toEqual({
    source_workspace_id: 'source',
    user_id: 'person',
  });
});
