import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { People } from '../src/features/people/people-page';
import { AuthContext } from '../src/lib/auth';
import { downloadCsv } from '../src/lib/exports';
import type { Identity } from '../src/types/api';

vi.mock('../src/lib/exports', () => ({ downloadCsv: vi.fn() }));
afterEach(() => {
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it('exports all selected people across pages after rechecking access', async () => {
  const identity: Identity = {
    user: { id: 'hr', display_name: 'HR' },
    grants: [{ permission: 'people.read', scope_type: 'global', scope_id: null }],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  const person = (id: string) => ({
    id,
    display_name: id === 'one' ? 'One' : 'Two',
    departments: [],
    status: 'active',
    verified_years: 0,
    profile_fields: {},
  });
  const fetcher = vi.fn().mockImplementation((path: string) => {
    if (path.includes('/people-page-fields')) return Promise.resolve(new Response('[]'));
    if (path.includes('/organization/tree'))
      return Promise.resolve(new Response('{"departments":[]}'));
    if (path.endsWith('/users/one'))
      return Promise.resolve(new Response(JSON.stringify(person('one'))));
    if (path.endsWith('/users/two'))
      return Promise.resolve(new Response(JSON.stringify(person('two'))));
    return Promise.resolve(
      new Response(
        JSON.stringify({ total: 30, items: [person(path.includes('page=2') ? 'two' : 'one')] }),
      ),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <People />
    </AuthContext.Provider>,
  );
  fireEvent.click(await screen.findByRole('checkbox', { name: 'Select One' }));
  fireEvent.click(screen.getByRole('button', { name: 'Next' }));
  fireEvent.click(await screen.findByRole('checkbox', { name: 'Select Two' }));
  fireEvent.click(screen.getByRole('button', { name: 'Export selected' }));
  await waitFor(() =>
    expect(downloadCsv).toHaveBeenCalledWith(
      'purrsonnel-selected.csv',
      [expect.objectContaining({ id: 'one' }), expect.objectContaining({ id: 'two' })],
      expect.any(Array),
    ),
  );
});
