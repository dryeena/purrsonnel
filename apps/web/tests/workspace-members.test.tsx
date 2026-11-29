import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { AddPersonButton } from '../src/features/lifecycle/add-person-button';
import { CreatePerson } from '../src/features/workspaces/create-person';
import { CreateWorkspace } from '../src/features/workspaces/create-workspace';
import { WorkspaceMembers } from '../src/features/workspaces/members-page';
import { AuthContext } from '../src/lib/auth';
import type { Identity } from '../src/types/api';

const identity: Identity = {
  user: { id: 'hr', display_name: 'HR' },
  workspace_id: 'workspace',
  grants: [{ permission: 'workspace.roles.manage', scope_type: 'global', scope_id: null }],
  dev_mode: false,
  identities: [],
  csrf_token: 'csrf',
};

afterEach(() => vi.unstubAllGlobals());

it('lets workspace HR update a member without offering the system administrator role', async () => {
  const fetcher = vi.fn().mockImplementation((path: string, init: RequestInit) => {
    if (init.method === 'PUT') return Promise.resolve(new Response('{"ok":true}'));
    if (path.endsWith('/organization/tree'))
      return Promise.resolve(
        new Response(
          JSON.stringify({
            departments: [{ id: 'gaming', name: 'Gaming' }],
            levels: [{ id: 'staff', label: 'Staff' }],
          }),
        ),
      );
    return Promise.resolve(
      new Response(
        JSON.stringify([
          {
            user_id: 'person',
            display_name: 'Aster',
            email: 'aster@example.invalid',
            role: 'member',
            status: 'active',
            personnel_level_id: 'staff',
            primary_department_id: 'gaming',
            volunteer_eligible: false,
            departments: ['gaming'],
          },
        ]),
      ),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <WorkspaceMembers />
    </AuthContext.Provider>,
  );
  fireEvent.click(await screen.findByRole('button', { name: 'Edit membership' }));
  expect(screen.queryByRole('button', { name: 'Create workspace' })).not.toBeInTheDocument();
  expect(screen.queryByRole('option', { name: 'System administrator' })).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Status'), { target: { value: 'inactive' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save status' }));
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path, init]) =>
          path.endsWith('/workspaces/workspace/members/person') &&
          init.method === 'PUT' &&
          JSON.parse(init.body).status === 'inactive',
      ),
    ).toBe(true),
  );
  expect(await screen.findByText('Saved.')).toBeVisible();
});

it('creates a workspace and announces that it is ready to select', async () => {
  const fetcher = vi.fn().mockResolvedValue(new Response('{"id":"new","name":"NYFF"}'));
  vi.stubGlobal('fetch', fetcher);
  render(<CreateWorkspace />);
  fireEvent.input(screen.getByLabelText('Workspace name'), { target: { value: ' NYFF ' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create workspace' }));
  expect(await screen.findByText(/NYFF was created/)).toBeVisible();
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual({ name: 'NYFF' });
});

it('creates a pending person in the selected workspace', async () => {
  const fetcher = vi
    .fn()
    .mockResolvedValue(new Response('{"id":"person","status":"pending_identity"}'));
  vi.stubGlobal('fetch', fetcher);
  render(<CreatePerson workspace="nyff" />);
  fireEvent.input(screen.getByLabelText('Display name'), { target: { value: ' Aster ' } });
  fireEvent.input(screen.getByLabelText('Email (optional)'), {
    target: { value: 'aster@example.invalid' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Add person' }));
  expect(await screen.findByText(/pending identity/)).toBeVisible();
  expect(fetcher.mock.calls[0][0]).toBe('/api/v1/workspaces/nyff/people');
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual({
    display_name: 'Aster',
    email: 'aster@example.invalid',
  });
});

it('creates a pending person from the people page in a second workspace', async () => {
  const fetcher = vi.fn().mockResolvedValue(new Response('{"id":"person"}'));
  vi.stubGlobal('fetch', fetcher);
  const hr = {
    ...identity,
    grants: [{ permission: 'people.edit', scope_type: 'global', scope_id: null }],
  } as Identity;
  render(
    <AuthContext.Provider value={hr}>
      <AddPersonButton />
    </AuthContext.Provider>,
  );
  fireEvent.click(screen.getByRole('button', { name: /Add pending profile/ }));
  expect(screen.queryByLabelText('Optional application intake')).not.toBeInTheDocument();
  fireEvent.input(screen.getByLabelText(/Display name/), { target: { value: 'Aster' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create pending profile' }));
  await waitFor(() => expect(fetcher).toHaveBeenCalledOnce());
  expect(fetcher.mock.calls[0][0]).toBe('/api/v1/workspaces/workspace/people');
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual({ display_name: 'Aster', email: null });
});
