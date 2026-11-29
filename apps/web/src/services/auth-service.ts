import type { Identity } from '../types/api';

import { api, ApiError, apiForWorkspace, setCsrf, setWorkspace } from './api-client';

export async function authenticate(): Promise<Identity> {
  const result = await api('/auth/dev/bootstrap', 'POST');
  setCsrf(result.csrf_token);
  const linkedWorkspace = new URLSearchParams(location.search).get('workspace');
  const uuid = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
  if (linkedWorkspace !== null && !uuid.test(linkedWorkspace))
    throw new Error('The workspace in this link is invalid.');
  const saved = sessionStorage.getItem('purrsonnel.workspace');
  const workspace = linkedWorkspace || (saved && uuid.test(saved) ? saved : null);
  let identity: Identity;
  try {
    // A saved workspace is only a preference; the server must authorize it again.
    identity = workspace
      ? await apiForWorkspace<Identity>(workspace, '/auth/me')
      : await api<Identity>('/auth/me');
    if (workspace) setWorkspace(workspace);
  } catch (error) {
    if (linkedWorkspace || !(error instanceof ApiError) || error.status !== 403) throw error;
    setWorkspace('');
    const available = await api<{ id: string }[]>('/workspaces');
    if (!available.length) throw error;
    identity = await apiForWorkspace<Identity>(available[0].id, '/auth/me');
    setWorkspace(available[0].id);
  }
  setCsrf(identity.csrf_token);
  return identity;
}
