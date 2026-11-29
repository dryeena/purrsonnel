import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Applications } from '../src/features/hiring/applications-page';
import { Finalize } from '../src/features/hiring/finalize-dialog';
import { Interviews } from '../src/features/hiring/interviews-page';
import { AuthContext } from '../src/lib/auth';
import type { Identity } from '../src/types/api';

afterEach(() => vi.unstubAllGlobals());

describe('final hiring review', () => {
  it('renders panel recommendations and submits only the explicitly confirmed decision', async () => {
    const fetcher = vi.fn().mockImplementation((_url: string, options: RequestInit) =>
      Promise.resolve(
        new Response(
          JSON.stringify(
            options.method === 'GET'
              ? [
                  {
                    id: 'interview',
                    application_id: 'application',
                    scheduled_start_at: '2026-11-09T12:00:00Z',
                    timezone: 'UTC',
                    panel: [
                      { user_id: 'reviewer', display_name: 'Aspen Lynx', response: 'approve' },
                    ],
                  },
                ]
              : { status: 'approved' },
          ),
        ),
      ),
    );
    vi.stubGlobal('fetch', fetcher);
    render(
      <Finalize
        application={{ id: 'application', applicant_name: 'Maple Bunny', position: 'Registration' }}
        onClose={vi.fn()}
      />,
    );
    expect(await screen.findByText('Aspen Lynx')).toBeVisible();
    expect(fetcher.mock.calls.some(([, options]) => options.method === 'POST')).toBe(false);

    fireEvent.change(screen.getByRole('combobox', { name: 'Final decision' }), {
      target: { value: 'approve' },
    });
    fireEvent.input(screen.getByRole('textbox', { name: 'Decision reason / HR override reason' }), {
      target: { value: 'Panel reviewed; ready to help.' },
    });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.submit(
      screen.getByRole('button', { name: 'Confirm final decision' }).closest('form')!,
    );

    await waitFor(() => expect(screen.getByText(/Application approved/)).toBeVisible());
    const submission = fetcher.mock.calls.find(([, options]) => options.method === 'POST');
    expect(submission?.[0]).toBe('/api/v1/applications/application/finalize');
    expect(JSON.parse(String(submission?.[1].body))).toMatchObject({
      decision: 'approve',
      reason: 'Panel reviewed; ready to help.',
    });
  });
});

it('lets an authorized hiring owner make the final decision directly from an interview', async () => {
  const identity: Identity = {
    user: { id: 'owner', display_name: 'Owner' },
    grants: [
      { permission: 'interviews.finalize', scope_type: 'department', scope_id: 'department' },
    ],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  const interview = {
    id: 'interview',
    application_id: 'application',
    application_status: 'interviewing',
    applicant_user_id: 'applicant',
    applicant_name: 'Maple Bunny',
    position: 'Registration',
    hiring_owner_user_id: 'owner',
    status: 'scheduled',
    scheduled_start_at: '2026-11-09T12:00:00Z',
    scheduled_end_at: '2026-11-09T12:30:00Z',
    timezone: 'UTC',
    location_label: 'Online',
    panel: [],
  };
  const fetcher = vi.fn().mockImplementation((url: string, options: RequestInit) => {
    if (options.method === 'POST') return Promise.resolve(new Response('{"status":"approved"}'));
    return Promise.resolve(
      new Response(JSON.stringify(url.includes('/interviews') ? [interview] : [])),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <Interviews />
    </AuthContext.Provider>,
  );
  fireEvent.click(await screen.findByRole('button', { name: 'Make final decision' }));
  fireEvent.change(screen.getByRole('combobox', { name: 'Final decision' }), {
    target: { value: 'approve' },
  });
  fireEvent.input(screen.getByRole('textbox', { name: 'Decision reason / HR override reason' }), {
    target: { value: 'Ready to join the team.' },
  });
  fireEvent.click(screen.getByRole('checkbox'));
  fireEvent.submit(screen.getByRole('button', { name: 'Confirm final decision' }).closest('form')!);
  expect(await screen.findByText(/Application approved/)).toBeVisible();
  expect(
    fetcher.mock.calls.some(
      ([url, options]) =>
        url === '/api/v1/applications/application/finalize' && options.method === 'POST',
    ),
  ).toBe(true);
});

it('opens a prefilled interview from an application and schedules it', async () => {
  const identity: Identity = {
    user: { id: 'hr', display_name: 'HR' },
    grants: [{ permission: 'interviews.manage', scope_type: 'global', scope_id: null }],
    dev_mode: false,
    identities: [],
    csrf_token: 'csrf',
  };
  const application = {
    id: 'application',
    applicant_name: 'Maple Bunny',
    position: 'Registration',
    department: 'Registration',
    status: 'submitted',
    hiring_owner_user_id: 'hr',
  };
  const fetcher = vi.fn().mockImplementation((url: string, options: RequestInit) => {
    if (options.method === 'POST') return Promise.resolve(new Response('{"id":"interview"}'));
    if (url.includes('/users?'))
      return Promise.resolve(new Response('{"items":[{"id":"panelist","display_name":"Aspen"}]}'));
    return Promise.resolve(new Response(JSON.stringify([application])));
  });
  vi.stubGlobal('fetch', fetcher);
  render(
    <AuthContext.Provider value={identity}>
      <Applications />
    </AuthContext.Provider>,
  );
  fireEvent.click(await screen.findByRole('button', { name: 'Schedule interview' }));
  expect((screen.getByLabelText(/Application/) as HTMLSelectElement).value).toBe('application');
  const start = (screen.getByLabelText(/Start \(your device timezone\)/) as HTMLInputElement).value;
  const end = (screen.getByLabelText(/End \(your device timezone\)/) as HTMLInputElement).value;
  expect(start).toBeTruthy();
  expect(new Date(end).getTime() - new Date(start).getTime()).toBe(30 * 60_000);
  fireEvent.click(await screen.findByLabelText('Aspen'));
  fireEvent.input(screen.getByLabelText(/Location/), { target: { value: 'Online' } });
  fireEvent.submit(screen.getByRole('dialog').querySelector('form')!);
  await waitFor(() =>
    expect(
      fetcher.mock.calls.some(
        ([url, options]) => url === '/api/v1/interviews' && options.method === 'POST',
      ),
    ).toBe(true),
  );
  const submission = fetcher.mock.calls.find(
    ([url, options]) => url === '/api/v1/interviews' && options.method === 'POST',
  );
  expect(JSON.parse(submission![1].body)).toMatchObject({
    application_id: 'application',
    panel: ['panelist'],
    location_label: 'Online',
  });
});
