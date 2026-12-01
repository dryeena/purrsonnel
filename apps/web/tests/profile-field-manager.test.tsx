import { fireEvent, render, screen, waitFor, within } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { ProfileFieldManager } from '../src/features/people/profile-field-manager';
import { setWorkspace } from '../src/services/api-client';

afterEach(() => {
  setWorkspace('');
  vi.unstubAllGlobals();
});

it('edits an existing field while keeping its type and values', async () => {
  const fetcher = vi.fn().mockImplementation((_path: string, init: RequestInit) =>
    Promise.resolve(
      new Response(
        init.method === 'GET'
          ? JSON.stringify([
              {
                id: 'field-1',
                key: 'area',
                label: 'Area',
                type: 'single_select',
                choices_json: ['Gaming', 'Panels'],
                active: true,
                visibility: 'personnel',
                editable_by: 'hr',
                show_on_people_page: true,
              },
            ])
          : '{"ok":true}',
      ),
    ),
  );
  vi.stubGlobal('fetch', fetcher);
  render(<ProfileFieldManager />);
  fireEvent.click(screen.getByRole('button', { name: 'Edit profile fields' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Edit Area' }));
  const editor = within(screen.getByRole('region', { name: 'Edit Area' }));
  fireEvent.input(editor.getByLabelText(/Field name/), { target: { value: 'Preferred area' } });
  fireEvent.input(editor.getByLabelText('Dropdown choices, one per line'), {
    target: { value: 'Gaming\nPanels\nVendors' },
  });
  fireEvent.click(editor.getByRole('button', { name: 'Save field' }));
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path, init]) =>
          path === '/api/v1/profile-fields/field-1' &&
          init.method === 'PATCH' &&
          JSON.parse(init.body).label === 'Preferred area' &&
          JSON.parse(init.body).choices.includes('Vendors'),
      ),
    ).toBe(true),
  );
});

it('creates a searchable dropdown in the selected workspace', async () => {
  const fetcher = vi
    .fn()
    .mockImplementation((_path: string, init: RequestInit) =>
      Promise.resolve(new Response(init.method === 'GET' ? '[]' : '{"id":"field"}')),
    );
  vi.stubGlobal('fetch', fetcher);
  setWorkspace('22222222-2222-4222-8222-222222222222');
  render(<ProfileFieldManager />);
  fireEvent.click(screen.getByRole('button', { name: 'Edit profile fields' }));
  fireEvent.input(screen.getByLabelText(/Field name/), { target: { value: 'Favorite area' } });
  fireEvent.change(screen.getByLabelText(/^Type/), { target: { value: 'single_select' } });
  fireEvent.change(screen.getByLabelText(/^Visibility/), { target: { value: 'personnel' } });
  fireEvent.change(screen.getByLabelText(/Who may edit/), { target: { value: 'hr' } });
  expect(screen.getByLabelText('Show as a column on the People page')).toBeChecked();
  fireEvent.input(screen.getByLabelText('Dropdown choices, one per line'), {
    target: { value: 'Gaming\nPanels' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Create field' }));
  await waitFor(() =>
    expect(fetcher.mock.calls.some(([, init]) => init.method === 'POST')).toBe(true),
  );
  const [path, init] = fetcher.mock.calls.find(([, init]) => init.method === 'POST')!;
  expect(path).toBe('/api/v1/profile-fields');
  expect(init.headers['X-Workspace-Id']).toBe('22222222-2222-4222-8222-222222222222');
  expect(JSON.parse(init.body)).toMatchObject({
    label: 'Favorite area',
    type: 'single_select',
    choices: ['Gaming', 'Panels'],
    show_on_people_page: true,
  });
  expect(JSON.parse(init.body).key).toMatch(/^field_[0-9a-f]{32}$/);
});

it('shows existing personnel fields as columns without exposing private fields', async () => {
  const fetcher = vi.fn().mockImplementation((_path: string, init: RequestInit) =>
    Promise.resolve(
      new Response(
        init.method === 'GET'
          ? JSON.stringify([
              {
                id: 'public',
                label: 'Shirt size',
                active: true,
                visibility: 'personnel',
                show_on_people_page: false,
              },
              {
                id: 'private',
                label: 'Private note',
                active: true,
                visibility: 'sensitive',
                show_on_people_page: false,
              },
            ])
          : '{"ok":true}',
      ),
    ),
  );
  vi.stubGlobal('fetch', fetcher);
  render(<ProfileFieldManager />);
  fireEvent.click(screen.getByRole('button', { name: 'Edit profile fields' }));
  const show = await screen.findByRole('button', { name: 'Show Shirt size on People table' });
  expect(screen.getByRole('button', { name: 'Show Private note on People table' })).toBeDisabled();
  fireEvent.click(show);
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([path, init]) =>
          path === '/api/v1/profile-fields/public' &&
          init.method === 'PATCH' &&
          JSON.parse(init.body).show_on_people_page === true,
      ),
    ).toBe(true),
  );
});
