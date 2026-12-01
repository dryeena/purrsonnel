import { render, screen } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { People } from '../src/features/people/people-page';
import { AuthContext } from '../src/lib/auth';
import type { Identity } from '../src/types/api';

afterEach(() => vi.unstubAllGlobals());

it('shows configured custom columns and renders boolean answers clearly', async () => {
  const identity: Identity = {
    user: { id: 'hr', display_name: 'HR' },
    grants: [{ permission: 'people.read', scope_type: 'global', scope_id: null }],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  vi.stubGlobal(
    'fetch',
    vi.fn().mockImplementation((path: string) => {
      if (path.includes('/people-page-fields'))
        return Promise.resolve(
          new Response(
            JSON.stringify([
              { id: 'shirt', key: 'shirt', label: 'Shirt size' },
              { id: 'ready', key: 'ready', label: 'Ready' },
            ]),
          ),
        );
      if (path.includes('/organization/tree'))
        return Promise.resolve(new Response('{"departments":[]}'));
      return Promise.resolve(
        new Response(
          JSON.stringify({
            total: 1,
            items: [
              {
                id: 'person',
                display_name: 'Aster',
                departments: [],
                status: 'active',
                verified_years: 0,
                profile_fields: { shirt: 'Large', ready: false },
              },
            ],
          }),
        ),
      );
    }),
  );
  render(
    <AuthContext.Provider value={identity}>
      <People />
    </AuthContext.Provider>,
  );
  expect(await screen.findByRole('button', { name: /Shirt size/ })).toBeVisible();
  expect(screen.getByRole('button', { name: /Ready/ })).toBeVisible();
  expect(await screen.findByText('Large')).toBeVisible();
  expect(screen.getByText('No')).toBeVisible();
});
