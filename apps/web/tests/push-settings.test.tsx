import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { PushSettings } from '../src/features/administration/push-settings';

afterEach(() => vi.unstubAllGlobals());

it('lets an administrator save the push operator contact', async () => {
  const fetcher = vi
    .fn()
    .mockImplementation((_path: string, init: RequestInit) =>
      Promise.resolve(
        new Response(
          init.method === 'GET'
            ? '{"subject":null,"key_configured":true,"enabled":false}'
            : '{"ok":true,"enabled":true}',
        ),
      ),
    );
  vi.stubGlobal('fetch', fetcher);
  render(<PushSettings />);
  fireEvent.input(await screen.findByLabelText(/Operator contact/), {
    target: { value: 'operator@example.org' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Save contact' }));
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([, init]) =>
          init.method === 'PUT' && JSON.parse(init.body).subject === 'mailto:operator@example.org',
      ),
    ).toBe(true),
  );
});
