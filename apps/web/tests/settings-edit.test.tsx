import { fireEvent, render, screen, waitFor, within } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { Settings } from '../src/features/administration/settings-page';
import { AuthContext } from '../src/lib/auth';
import type { Identity } from '../src/types/api';

afterEach(() => vi.unstubAllGlobals());

it('opens an existing profile definition from Settings and saves a correction', async () => {
  const identity: Identity = {
    user: { id: 'admin', display_name: 'Admin', is_system_admin: true },
    grants: [{ permission: 'settings.manage', scope_type: 'global', scope_id: null }],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  const field = {
    id: 'f1',
    key: 'shirt',
    label: 'Shirt size',
    type: 'text',
    visibility: 'personnel',
    editable_by: 'hr',
    show_on_people_page: true,
    active: true,
    choices_json: [],
    validation_json: { max_length: 100 },
  };
  const fetcher = vi.fn().mockImplementation((path: string, init: RequestInit) => {
    if (init.method === 'PATCH') return Promise.resolve(new Response('{"ok":true}'));
    if (path.endsWith('/profile-fields'))
      return Promise.resolve(new Response(JSON.stringify([field])));
    if (path.endsWith('/organization/tree'))
      return Promise.resolve(
        new Response('{"levels":[],"departments":[],"divisions":[],"events":[]}'),
      );
    if (path.endsWith('/permission-grants'))
      return Promise.resolve(new Response('{"permissions":[],"items":[]}'));
    return Promise.resolve(new Response('[]'));
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <Settings />
    </AuthContext.Provider>,
  );
  fireEvent.click(await screen.findByRole('button', { name: 'Edit Shirt size' }));
  const editor = within(await screen.findByRole('region', { name: 'Edit Shirt size' }));
  fireEvent.input(editor.getByLabelText(/Field name/), { target: { value: 'T-shirt size' } });
  fireEvent.click(editor.getByRole('button', { name: 'Save field' }));
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path, init]) =>
          path.endsWith('/profile-fields/f1') &&
          init.method === 'PATCH' &&
          JSON.parse(init.body).label === 'T-shirt size',
      ),
    ).toBe(true),
  );
});
