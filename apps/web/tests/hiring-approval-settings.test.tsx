import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { HiringApprovalSettings } from '../src/features/hiring/hiring-approval-settings';

afterEach(() => vi.unstubAllGlobals());

it('lets workspace HR enable approval and authorize a specific staff member', async () => {
  const fetcher = vi.fn().mockImplementation((url: string, options: RequestInit) => {
    if (options.method === 'PUT') return Promise.resolve(new Response('{"ok":true}'));
    if (url.includes('/users?'))
      return Promise.resolve(
        new Response(
          '{"items":[{"id":"lead","display_name":"Lead Person","personnel_level_id":"level"}]}',
        ),
      );
    return Promise.resolve(
      new Response(
        '{"can_manage":true,"require_interview_approval":false,"require_hiring_approval":false,"authorizations":[]}',
      ),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  render(<HiringApprovalSettings />);
  fireEvent.click(await screen.findByRole('button', { name: 'Hiring approval settings' }));
  fireEvent.click(screen.getByLabelText('Require HR authorization to schedule interviews'));
  fireEvent.click(screen.getByRole('button', { name: 'Save approval settings' }));
  await waitFor(() =>
    expect(fetcher).toHaveBeenCalledWith(
      '/api/v1/hiring/approval-settings',
      expect.objectContaining({
        method: 'PUT',
        body: JSON.stringify({ require_interview_approval: true, require_hiring_approval: false }),
      }),
    ),
  );
  await screen.findByRole('option', { name: 'Lead Person' });
  fireEvent.change(screen.getByLabelText('Staff member'), { target: { value: 'lead' } });
  fireEvent.click(screen.getByLabelText('Authorized to schedule interviews'));
  fireEvent.click(screen.getByRole('button', { name: 'Save authorization' }));
  await waitFor(() =>
    expect(fetcher).toHaveBeenCalledWith(
      '/api/v1/hiring/authorizations/lead',
      expect.objectContaining({
        method: 'PUT',
        body: JSON.stringify({ can_schedule_interviews: true, can_approve_applications: false }),
      }),
    ),
  );
});
