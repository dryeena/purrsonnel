import { fireEvent, render, screen } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { Organization } from '../src/features/administration/organization-page';
import { AuthContext } from '../src/lib/auth';

afterEach(() => vi.unstubAllGlobals());
const tree = {
  divisions: [
    {
      id: 'div',
      name: 'Experience',
      lead_user_id: 'head',
      lead_name: 'Avery Head',
      description: '',
    },
  ],
  departments: [
    { id: 'reg', name: 'Registration', division_id: 'div', description: '' },
    { id: 'guest', name: 'Guest Services', division_id: 'div', description: '' },
  ],
};
function show(
  user: object,
  grants: { permission: string; scope_type: 'global'; scope_id: null }[] = [],
) {
  vi.stubGlobal(
    'fetch',
    vi.fn().mockImplementation(() => Promise.resolve(new Response(JSON.stringify(tree)))),
  );
  render(
    <AuthContext.Provider
      value={{ user, grants, dev_mode: false, identities: [], csrf_token: 'x' }}
    >
      <Organization />
    </AuthContext.Provider>,
  );
}
it('shows a person their own department and expands the full organization', async () => {
  show({ id: 'staff', primary_department_id: 'reg', departments: [{ id: 'reg' }] });
  expect(await screen.findByText('Registration')).toBeVisible();
  expect(screen.queryByText('Guest Services')).not.toBeInTheDocument();
  expect(screen.getByText('Head: Avery Head')).toBeVisible();
  fireEvent.click(screen.getByRole('button', { name: 'See all' }));
  expect(screen.getByText('Guest Services')).toBeVisible();
});
it('shows a division head all departments they can read', async () => {
  show({ id: 'head', primary_department_id: 'reg', departments: [{ id: 'reg' }] }, [
    { permission: 'people.read', scope_type: 'global', scope_id: null },
  ]);
  expect(await screen.findByText('Registration')).toBeVisible();
  expect(screen.getByText('Guest Services')).toBeVisible();
});
