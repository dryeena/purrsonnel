import { fireEvent, render, screen, waitFor, within } from '@testing-library/preact';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Schedules } from '../src/features/schedules';
import { AuthContext } from '../src/lib/auth';

const identity = {
  user: { id: 'volunteer', volunteer_eligible: true },
  grants: [],
  dev_mode: false,
  identities: [],
  csrf_token: 'test',
};
afterEach(() => vi.unstubAllGlobals());
function showSchedule(response: Response) {
  vi.stubGlobal(
    'fetch',
    vi
      .fn()
      .mockImplementation((url: string) =>
        Promise.resolve(
          url.endsWith('/organization/tree')
            ? new Response(JSON.stringify({ departments: [], events: [] }))
            : response,
        ),
      ),
  );
  render(
    <AuthContext.Provider value={identity}>
      <Schedules />
    </AuthContext.Provider>,
  );
}
describe('schedules', () => {
  it('shows staff their own shifts first and lets them browse openings in another department', async () => {
    const start = new Date();
    start.setHours(10, 0, 0, 0);
    const shift = {
      department_id: 'reg',
      department: 'Registration',
      event: 'FWA',
      starts_at: start.toISOString(),
      ends_at: new Date(start.getTime() + 3600000).toISOString(),
      assigned: [],
      assigned_count: 0,
      slots: 2,
    };
    showSchedule(
      new Response(
        JSON.stringify([
          { ...shift, id: 'mine', title: 'My shift', claimed_by_me: true },
          { ...shift, id: 'open', title: 'Open shift', claimed_by_me: false },
        ]),
      ),
    );
    expect(await screen.findByText('My shift')).toBeVisible();
    expect(screen.queryByText('Open shift')).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Schedule view'), { target: { value: 'openings' } });
    expect(await screen.findByText('Open shift')).toBeVisible();
  });
  it('uses a consistent color for each department without duplicating shifts', async () => {
    const start = new Date();
    start.setHours(10, 0, 0, 0);
    const shift = {
      department: 'Registration',
      department_id: 'reg',
      event: 'FWA',
      starts_at: start.toISOString(),
      ends_at: new Date(start.getTime() + 3600000).toISOString(),
      assigned: [],
      assigned_count: 0,
      slots: 1,
    };
    showSchedule(
      new Response(
        JSON.stringify([
          { ...shift, id: 'one', title: 'First' },
          { ...shift, id: 'two', title: 'Second' },
          {
            ...shift,
            id: 'three',
            title: 'Third',
            department: 'Programming',
            department_id: 'prog',
          },
        ]),
      ),
    );
    fireEvent.change(screen.getByLabelText('Schedule view'), { target: { value: 'openings' } });
    const first = await screen.findByRole('button', { name: /First/ });
    const second = screen.getByRole('button', { name: /Second/ });
    const third = screen.getByRole('button', { name: /Third/ });
    expect(first.style.borderLeftColor).toBe(second.style.borderLeftColor);
    expect(first.style.borderLeftColor).not.toBe(third.style.borderLeftColor);
    expect(screen.getAllByText('First')).toHaveLength(1);
  });
  it('starts the selected event week on the day before the event', async () => {
    vi.stubGlobal(
      'fetch',
      vi
        .fn()
        .mockImplementation((url: string) =>
          Promise.resolve(
            url.endsWith('/organization/tree')
              ? new Response(
                  '{"departments":[],"events":[{"id":"event","name":"FWA","starts_at":"2027-05-07T12:00:00"}]}',
                )
              : new Response('[]'),
          ),
        ),
    );
    render(
      <AuthContext.Provider value={identity}>
        <Schedules />
      </AuthContext.Provider>,
    );
    await screen.findByRole('option', { name: 'FWA' });
    fireEvent.change(screen.getByLabelText('Event'), { target: { value: 'event' } });
    expect(screen.getByText(/5\/6\/2027.*5\/12\/2027/)).toBeVisible();
  });
  it('opens shift details directly from the weekly calendar', async () => {
    const start = new Date();
    start.setHours(10, 0, 0, 0);
    const end = new Date(start.getTime() + 3600000);
    showSchedule(
      new Response(
        JSON.stringify([
          {
            id: 'today',
            title: 'Desk coverage',
            department: 'Registration',
            event: 'FWA',
            starts_at: start.toISOString(),
            ends_at: end.toISOString(),
            assigned: [],
            assigned_count: 0,
            slots: 1,
            claimed_by_me: false,
          },
        ]),
      ),
    );
    fireEvent.change(screen.getByLabelText('Schedule view'), { target: { value: 'openings' } });
    const card = await screen.findByRole('button', { name: /Desk coverage/ });
    fireEvent.click(card);
    expect(screen.getByRole('dialog', { name: 'Desk coverage' })).toBeVisible();
    expect(screen.getAllByRole('button', { name: 'Claim opening' })).toHaveLength(1);
  });
  it('shows an empty state when there are no shifts', async () => {
    showSchedule(new Response('[]'));
    expect(await screen.findByText('No shifts scheduled yet')).toBeVisible();
  });
  it('shows an error when the schedule request fails', async () => {
    showSchedule(new Response('{"detail":"Schedule unavailable"}', { status: 503 }));
    expect(await screen.findByText('Schedule unavailable')).toBeVisible();
  });
  it('shows a volunteer an available opening', async () => {
    const start = new Date();
    start.setHours(10, 0, 0, 0);
    showSchedule(
      new Response(
        JSON.stringify([
          {
            id: 'one',
            title: 'Welcome',
            department: 'Registration',
            event: 'FWA',
            starts_at: start.toISOString(),
            ends_at: new Date(start.getTime() + 7200000).toISOString(),
            assigned: [],
            assigned_count: 0,
            slots: 1,
            claimed_by_me: false,
          },
        ]),
      ),
    );
    fireEvent.change(screen.getByLabelText('Schedule view'), { target: { value: 'openings' } });
    expect(await screen.findByText('Welcome')).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: /Welcome/ }));
    expect(screen.getByRole('button', { name: 'Claim opening' })).toBeVisible();
  });
  it('allows a lead to assign staff from another department', async () => {
    const lead = { ...identity, user: { id: 'lead', volunteer_eligible: false } };
    const start = new Date();
    start.setHours(10, 0, 0, 0);
    const fetcher = vi.fn().mockImplementation((url: string, options: RequestInit) => {
      if (options.method === 'POST') return Promise.resolve(new Response('{"ok":true}'));
      if (url.endsWith('/organization/tree'))
        return Promise.resolve(new Response('{"departments":[],"events":[]}'));
      if (url.includes('/schedules/staff'))
        return Promise.resolve(new Response('[{"id":"staff","display_name":"River Wolf"}]'));
      return Promise.resolve(
        new Response(
          JSON.stringify([
            {
              id: 'one',
              department_id: 'reg',
              title: 'Welcome',
              department: 'Registration',
              event: 'FWA',
              starts_at: start.toISOString(),
              ends_at: new Date(start.getTime() + 7200000).toISOString(),
              assigned: [],
              assigned_count: 0,
              slots: 1,
              can_manage: true,
            },
          ]),
        ),
      );
    });
    vi.stubGlobal('fetch', fetcher);
    render(
      <AuthContext.Provider value={lead}>
        <Schedules />
      </AuthContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText('Schedule view'), { target: { value: 'openings' } });
    fireEvent.click(await screen.findByRole('button', { name: /Welcome/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Assign staff' }));
    const picker = await screen.findByRole('combobox', { name: 'Staff member' });
    await screen.findByRole('option', { name: 'River Wolf' });
    fireEvent.change(picker, { target: { value: 'staff' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Assign' }).closest('form')!);
    await waitFor(() =>
      expect(fetcher).toHaveBeenCalledWith(
        '/api/v1/schedules/one/assignments',
        expect.objectContaining({ method: 'POST', body: '{"user_id":"staff"}' }),
      ),
    );
  });
  it('opens shift creation with the selected calendar day and time', async () => {
    const lead = {
      ...identity,
      grants: [{ permission: 'people.edit', scope_type: 'global' as const, scope_id: null }],
    };
    vi.stubGlobal(
      'fetch',
      vi
        .fn()
        .mockImplementation((url: string) =>
          Promise.resolve(
            url.endsWith('/organization/tree')
              ? new Response('{"departments":[{"id":"reg","name":"Registration"}],"events":[]}')
              : new Response('[]'),
          ),
        ),
    );
    render(
      <AuthContext.Provider value={lead}>
        <Schedules />
      </AuthContext.Provider>,
    );
    const slots = await screen.findAllByRole('button', { name: /^Add shift / });
    expect(slots).toHaveLength(336);
    fireEvent.click(slots[7]);
    const starts = screen.getByLabelText(/^Starts/) as HTMLInputElement;
    expect(starts.value).toMatch(/T00:30$/);
  });
  it('copies the last created shift into a Shift-clicked time slot', async () => {
    const lead = {
      ...identity,
      grants: [{ permission: 'people.edit', scope_type: 'global' as const, scope_id: null }],
    };
    vi.stubGlobal(
      'fetch',
      vi.fn().mockImplementation((url: string, options: RequestInit) => {
        if (options.method === 'POST') return Promise.resolve(new Response('{"id":"created"}'));
        return Promise.resolve(
          url.endsWith('/organization/tree')
            ? new Response(
                '{"departments":[{"id":"reg","name":"Registration"}],"events":[{"id":"event","name":"FWA"}]}',
              )
            : new Response('[]'),
        );
      }),
    );
    render(
      <AuthContext.Provider value={lead}>
        <Schedules />
      </AuthContext.Provider>,
    );
    const slots = await screen.findAllByRole('button', { name: /^Add shift / });
    fireEvent.click(slots[0]);
    fireEvent.change(screen.getAllByLabelText(/^Event/)[1], { target: { value: 'event' } });
    fireEvent.change(within(screen.getByRole('dialog')).getByLabelText(/^Department/), {
      target: { value: 'reg' },
    });
    fireEvent.input(screen.getByLabelText(/^Shift title/), { target: { value: 'Welcome desk' } });
    const starts = (screen.getByLabelText(/^Starts/) as HTMLInputElement).value;
    const end = new Date(starts);
    end.setHours(end.getHours() + 2);
    const endValue = starts.slice(0, 11) + String(end.getHours()).padStart(2, '0') + ':00';
    fireEvent.input(screen.getByLabelText(/^Ends/), { target: { value: endValue } });
    fireEvent.submit(screen.getByRole('button', { name: 'Publish shift' }).closest('form')!);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    fireEvent.click(slots[1], { shiftKey: true });
    expect((screen.getByLabelText(/^Shift title/) as HTMLInputElement).value).toBe('Welcome desk');
    const copiedStart = (screen.getByLabelText(/^Starts/) as HTMLInputElement).value;
    const copiedEnd = (screen.getByLabelText(/^Ends/) as HTMLInputElement).value;
    expect(new Date(copiedEnd).getTime() - new Date(copiedStart).getTime()).toBe(
      2 * 60 * 60 * 1000,
    );
    expect(copiedStart).not.toBe(starts);
  });
});
