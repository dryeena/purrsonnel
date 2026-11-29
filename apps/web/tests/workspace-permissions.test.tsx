import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { PermissionManager } from '../src/features/configuration/permission-manager';

afterEach(() => vi.unstubAllGlobals());

it('finds workspace people for grants and does not offer system access as a minimum level', async () => {
  const fetcher = vi.fn().mockImplementation((path: string, init: RequestInit) => {
    if (init.method === 'POST') return Promise.resolve(new Response('{"id":"grant"}'));
    if (path.includes('/permission-grants'))
      return Promise.resolve(
        new Response(
          JSON.stringify({ permissions: ['requests.send', 'settings.manage'], items: [] }),
        ),
      );
    if (path.includes('/permission-thresholds')) return Promise.resolve(new Response('[]'));
    if (path.includes('/organization/tree'))
      return Promise.resolve(new Response('{"departments":[],"divisions":[]}'));
    return Promise.resolve(new Response('{"items":[{"id":"person","display_name":"Aster"}]}'));
  });
  vi.stubGlobal('fetch', fetcher);
  render(<PermissionManager />);
  await screen.findByRole('option', { name: 'Requests send' });
  expect(screen.queryByRole('option', { name: 'Settings manage' })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '+ Grant permission' }));
  fireEvent.input(screen.getByLabelText('Search people'), { target: { value: 'Aster' } });
  await waitFor(() =>
    expect(fetcher.mock.calls.some(([path]) => path.includes('/users?q=Aster'))).toBe(true),
  );
  expect(await screen.findByRole('option', { name: 'Aster' })).toBeVisible();
});
