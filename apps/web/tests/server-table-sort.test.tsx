import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { Audit } from '../src/features/administration/audit-page';

afterEach(() => vi.unstubAllGlobals());

it('requests the selected sort from the server before paginating audit history', async () => {
  const fetcher = vi.fn().mockImplementation(() =>
    Promise.resolve(
      new Response(
        JSON.stringify([
          {
            id: 'event',
            created_at: '2026-01-01T00:00:00Z',
            actor_name: 'Person',
            action: 'updated',
            resource_type: 'user',
            resource_id: null,
            after_json: null,
          },
        ]),
      ),
    ),
  );
  vi.stubGlobal('fetch', fetcher);
  render(<Audit />);
  fireEvent.click(await screen.findByRole('button', { name: 'ACTOR' }));
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path]) =>
          String(path).includes('page=1') &&
          String(path).includes('sort=actor_name') &&
          String(path).includes('order=asc'),
      ),
    ).toBe(true),
  );
  expect(await screen.findByRole('columnheader', { name: 'ACTOR' })).toHaveAttribute(
    'aria-sort',
    'ascending',
  );
});
