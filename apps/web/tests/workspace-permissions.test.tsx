import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { PermissionManager } from '../src/features/configuration/permission-manager';

afterEach(() => vi.unstubAllGlobals());

it('assigns a permission to the rank of a personnel level', async () => {
  const fetcher = vi.fn().mockImplementation((path: string, init: RequestInit) => {
    if (init.method === 'PUT') return Promise.resolve(new Response('{"ok":true}'));
    if (path.includes('/permission-grants'))
      return Promise.resolve(
        new Response(
          JSON.stringify({ permissions: ['requests.send', 'settings.manage'], items: [] }),
        ),
      );
    if (path.includes('/permission-thresholds')) return Promise.resolve(new Response('[]'));
    return Promise.resolve(
      new Response(
        JSON.stringify({
          levels: [
            { id: 'staff', label: 'Staff', rank: 10 },
            { id: 'lead', label: 'Lead', rank: 20 },
          ],
        }),
      ),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  render(<PermissionManager />);
  await screen.findByRole('option', { name: 'Lead · rank 20' });
  expect(screen.queryByRole('option', { name: 'Settings manage' })).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText(/Permission/), { target: { value: 'requests.send' } });
  fireEvent.change(screen.getByLabelText(/Minimum personnel level/), { target: { value: '20' } });
  fireEvent.submit(screen.getByRole('button', { name: 'Save permission' }).closest('form')!);
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path, init]) =>
          path.endsWith('/permission-thresholds') &&
          init.method === 'PUT' &&
          JSON.parse(init.body).minimum_rank === 20,
      ),
    ).toBe(true),
  );
});
