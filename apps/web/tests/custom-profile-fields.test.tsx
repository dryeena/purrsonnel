import { render, screen } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { CustomProfileFields } from '../src/features/configuration/custom-profile-fields';
import { AuthContext } from '../src/lib/auth';
import type { Identity } from '../src/types/api';

afterEach(() => vi.unstubAllGlobals());

it('shows the dropdown without repeating its selected value as a separate result', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify([
          {
            id: 'field',
            label: 'Favorite area',
            type: 'single_select',
            editable_by: 'self',
            choices: ['Gaming', 'Panels'],
            value: 'Gaming',
          },
        ]),
      ),
    ),
  );
  const identity: Identity = {
    user: { id: 'person' },
    grants: [],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  render(
    <AuthContext.Provider value={identity}>
      <CustomProfileFields personId="person" editing />
    </AuthContext.Provider>,
  );
  const dropdown = await screen.findByRole('combobox', { name: 'Favorite area' });
  expect(dropdown).toHaveValue('Gaming');
  expect(screen.queryByText('Gaming', { selector: 'strong' })).not.toBeInTheDocument();
});
