import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { BulkEdit, BulkPeoplePicker } from '../src/features/people/bulk-edit';

afterEach(() => vi.unstubAllGlobals());

it('reviews and applies a custom field for only the selected people', async () => {
  const fetcher = vi.fn().mockImplementation((url: string, options: RequestInit) => {
    if (url.endsWith('/profile-fields'))
      return Promise.resolve(
        new Response(
          JSON.stringify([
            {
              id: 'field',
              label: 'Shirt size',
              type: 'single_select',
              active: true,
              choices_json: ['Small', 'Large'],
            },
          ]),
        ),
      );
    if (url.endsWith('/preview'))
      return Promise.resolve(
        new Response(
          JSON.stringify({
            id: 'preview',
            count: 1,
            operation: { value: 'Large' },
            targets: [{ id: 'one', display_name: 'Maple', before: 'Small' }],
          }),
        ),
      );
    if (options.method === 'POST')
      return Promise.resolve(
        new Response(JSON.stringify({ results: [{ id: 'one', status: 'updated' }] })),
      );
    return Promise.resolve(new Response('{}'));
  });
  vi.stubGlobal('fetch', fetcher);
  render(<BulkEdit ids={['one']} onClose={vi.fn()} />);
  await screen.findByRole('option', { name: 'Shirt size' });
  fireEvent.change(screen.getByLabelText('Field'), { target: { value: 'field' } });
  fireEvent.change(screen.getByLabelText(/New value/), { target: { value: 'Large' } });
  fireEvent.submit(screen.getByRole('button', { name: 'Preview changes' }).closest('form')!);
  expect(await screen.findByText('Maple')).toBeVisible();
  expect(JSON.parse(fetcher.mock.calls.find(([url]) => url.endsWith('/preview'))![1].body)).toEqual(
    { user_ids: ['one'], operation: { field: 'profile_field', field_id: 'field', value: 'Large' } },
  );
  fireEvent.click(screen.getByLabelText(/I confirm these changes/));
  fireEvent.submit(screen.getByRole('button', { name: 'Apply changes' }).closest('form')!);
  await waitFor(() => expect(screen.getByText(/1 updated/)).toBeVisible());
});

it('allows people to be selected from the bulk actions picker', async () => {
  vi.stubGlobal(
    'fetch',
    vi
      .fn()
      .mockResolvedValue(
        new Response(JSON.stringify({ total: 1, items: [{ id: 'one', display_name: 'Maple' }] })),
      ),
  );
  render(<BulkPeoplePicker onClose={vi.fn()} />);
  fireEvent.click(await screen.findByLabelText('Maple'));
  expect(screen.getByText('1 selected')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Edit selected people' })).toBeEnabled();
});
