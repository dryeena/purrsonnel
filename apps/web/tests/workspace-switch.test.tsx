import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { getWorkspace, setWorkspace } from '../src/services/api-client';
import type { Identity } from '../src/types/api';

const fwa = '00000000-0000-4000-8000-000000000001';
const nyff = '00000000-0000-4000-8000-000000000002';
const identity: Identity = {
  user: { id: 'person', display_name: 'Test Person' },
  workspace_id: fwa,
  grants: [],
  dev_mode: false,
  identities: [],
  csrf_token: 'csrf',
};

vi.mock('../src/services/auth-service', () => ({ authenticate: () => Promise.resolve(identity) }));
vi.mock('../src/components/app-status', () => ({ AppStatus: () => null }));
vi.mock('../src/components/feedback', () => ({ Feedback: () => null }));
vi.mock('../src/components/install', () => ({ InstallApp: () => null }));
vi.mock('../src/components/notifications', () => ({ Notifications: () => null }));
vi.mock('../src/features/administration', () => ({
  Audit: () => null,
  Lists: () => null,
  Organization: () => null,
  Reports: () => null,
  Settings: () => null,
}));
vi.mock('../src/features/dashboard', () => ({ Dashboard: () => null }));
vi.mock('../src/features/hiring', () => ({
  Applications: () => null,
  Interviews: () => null,
  Positions: () => null,
}));
vi.mock('../src/features/people', () => ({ People: () => null }));
vi.mock('../src/features/requests', () => ({ Requests: () => null }));
vi.mock('../src/features/schedules', () => ({ Schedules: () => null }));
vi.mock('../src/features/terms', () => ({ Terms: () => null }));
vi.mock('../src/features/volunteers', () => ({ Volunteers: () => null }));

import { App } from '../src/app';

afterEach(() => {
  cleanup();
  setWorkspace('');
  vi.unstubAllGlobals();
});

it('validates the chosen workspace before switching the application context', async () => {
  const fetcher = vi.fn().mockImplementation((path: string, options: RequestInit) => {
    if (path.endsWith('/workspaces')) {
      return Promise.resolve(
        new Response(
          JSON.stringify([
            { id: fwa, name: 'FWA', role: 'hr' },
            { id: nyff, name: 'NYFF', role: 'hr' },
          ]),
        ),
      );
    }
    if (path.endsWith('/auth/me')) {
      const selected = (options.headers as Record<string, string>)['X-Workspace-Id'];
      return Promise.resolve(
        new Response(JSON.stringify({ ...identity, workspace_id: selected || fwa })),
      );
    }
    return Promise.resolve(new Response('{}'));
  });
  vi.stubGlobal('fetch', fetcher);
  render(<App />);
  expect(await screen.findByRole('option', { name: 'NYFF' })).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Workspace'), { target: { value: nyff } });
  await waitFor(() => expect(screen.getByLabelText('Workspace')).toHaveValue(nyff));
  expect(getWorkspace()).toBe(nyff);
  expect(
    fetcher.mock.calls.some(
      ([path, options]) => path.endsWith('/auth/me') && options.headers['X-Workspace-Id'] === nyff,
    ),
  ).toBe(true);
});

it('keeps the current workspace when access is rejected', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn().mockImplementation((path: string) => {
      if (path.endsWith('/workspaces'))
        return Promise.resolve(
          new Response(
            JSON.stringify([
              { id: fwa, name: 'FWA', role: 'hr' },
              { id: nyff, name: 'NYFF', role: 'hr' },
            ]),
          ),
        );
      return Promise.resolve(new Response('{"detail":"Access denied"}', { status: 403 }));
    }),
  );
  render(<App />);
  expect(await screen.findByRole('option', { name: 'NYFF' })).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Workspace'), { target: { value: nyff } });
  expect(await screen.findByText('Access denied')).toBeVisible();
  expect(screen.getByLabelText('Workspace')).toHaveValue(fwa);
  expect(getWorkspace()).toBe('');
});
