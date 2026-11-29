import type { Row } from '../types/api';

let csrf = '';
let workspace = '';

export function setCsrf(value: string) {
  csrf = value;
}

/** Change the active workspace for subsequent requests and clear loaded views. */
export function setWorkspace(value: string) {
  if (value) sessionStorage.setItem('purrsonnel.workspace', value);
  else sessionStorage.removeItem('purrsonnel.workspace');
  if (workspace === value) return;
  workspace = value;
  window.dispatchEvent(new Event('purrsonnel:workspace-changed'));
}

export function getWorkspace() {
  return workspace;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

async function request<T>(
  path: string,
  method: string,
  body: unknown,
  selectedWorkspace: string,
): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api/v1${path}`, {
      method,
      credentials: 'same-origin',
      headers: {
        'Content-Type': 'application/json',
        ...(csrf ? { 'X-CSRF-Token': csrf } : {}),
        ...(selectedWorkspace ? { 'X-Workspace-Id': selectedWorkspace } : {}),
      },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
  } catch {
    throw new Error(
      navigator.onLine
        ? 'Purrsonnel could not be reached. Your action was not confirmed; check your connection and try again.'
        : 'You’re offline. Reconnect to load your workspace or save changes.',
    );
  }
  if (response.status === 204) return undefined as T;
  const result = await response.json().catch(() => {
    if (response.ok) throw new Error('Purrsonnel returned an invalid or empty response.');
    return {};
  });
  if (!response.ok)
    throw new ApiError(response.status, result.detail || `Request failed (${response.status})`);
  return result as T;
}

export function api<T = Row>(path: string, method = 'GET', body?: unknown): Promise<T> {
  return request<T>(path, method, body, workspace);
}

/** Check a workspace before changing the context used by the rest of the app. */
export function apiForWorkspace<T = Row>(workspaceId: string, path: string): Promise<T> {
  return request<T>(path, 'GET', undefined, workspaceId);
}
