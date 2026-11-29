import { useState } from 'preact/hooks';

import { ErrorBox, Panel } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';

export function CreateWorkspace() {
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');

  async function create() {
    setBusy(true);
    setError('');
    setMessage('');
    try {
      const workspace = await api<{ name: string }>('/workspaces', 'POST', { name: name.trim() });
      setMessage(
        `${workspace.name} was created. Choose it from the workspace selector to set it up.`,
      );
      setName('');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Panel
      title="Create a workspace"
      description="Each workspace has its own teams, schedules, policies, and permissions."
    >
      <label class="field">
        Workspace name
        <input
          value={name}
          maxLength={120}
          onInput={(event) => setName(event.currentTarget.value)}
        />
      </label>
      {error && <ErrorBox message={error} />}
      {message && <p role="status">{message}</p>}
      <button
        type="button"
        class="button secondary"
        disabled={busy || !name.trim()}
        onClick={() => void create()}
      >
        Create workspace
      </button>
    </Panel>
  );
}
