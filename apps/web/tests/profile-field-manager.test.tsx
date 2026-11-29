import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { ProfileFieldManager } from '../src/features/people/profile-field-manager';
import { setWorkspace } from '../src/services/api-client';

afterEach(() => {
  setWorkspace('');
  vi.unstubAllGlobals();
});

it('creates a searchable dropdown in the selected workspace', async () => {
  const fetcher = vi.fn().mockResolvedValue(new Response('{"id":"field"}'));
  vi.stubGlobal('fetch', fetcher);
  setWorkspace('22222222-2222-4222-8222-222222222222');
  render(<ProfileFieldManager />);
  fireEvent.click(screen.getByRole('button', { name: 'Edit profile fields' }));
  fireEvent.input(screen.getByLabelText(/Unique identifier/), {
    target: { value: 'favorite_area' },
  });
  fireEvent.input(screen.getByLabelText(/Display label/), { target: { value: 'Favorite area' } });
  fireEvent.change(screen.getByLabelText(/^Type/), { target: { value: 'single_select' } });
  fireEvent.change(screen.getByLabelText(/^Visibility/), { target: { value: 'personnel' } });
  fireEvent.change(screen.getByLabelText(/Who may edit/), { target: { value: 'hr' } });
  fireEvent.click(screen.getByLabelText('Show as a column on the People page'));
  fireEvent.input(screen.getByLabelText('Dropdown choices, one per line'), {
    target: { value: 'Gaming\nPanels' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Create field' }));
  await waitFor(() => expect(fetcher).toHaveBeenCalledOnce());
  const [path, init] = fetcher.mock.calls[0];
  expect(path).toBe('/api/v1/profile-fields');
  expect(init.headers['X-Workspace-Id']).toBe('22222222-2222-4222-8222-222222222222');
  expect(JSON.parse(init.body)).toMatchObject({
    key: 'favorite_area',
    type: 'single_select',
    choices: ['Gaming', 'Panels'],
    show_on_people_page: true,
  });
});
