import { useState } from 'preact/hooks';

import { ErrorBox, Panel } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';

export function CreatePerson({ workspace }: { workspace: string }) {
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  async function create() {
    setBusy(true);
    setError('');
    setMessage('');
    try {
      await api(`/workspaces/${workspace}/people`, 'POST', {
        display_name: name.trim(),
        email: email.trim() || null,
      });
      setMessage(
        'Person added with a pending identity. Link and verify their identity before activation.',
      );
      setName('');
      setEmail('');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Panel
      title="Add a person"
      description="Create a new person in this workspace. To add someone who already exists, use Share workspaces."
    >
      <label class="field">
        Display name
        <input value={name} maxLength={120} onInput={(e) => setName(e.currentTarget.value)} />
      </label>
      <label class="field">
        Email (optional)
        <input
          type="email"
          value={email}
          maxLength={254}
          onInput={(e) => setEmail(e.currentTarget.value)}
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
        Add person
      </button>
    </Panel>
  );
}
