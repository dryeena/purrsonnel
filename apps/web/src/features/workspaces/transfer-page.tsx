import { useEffect, useState } from 'preact/hooks';

import { ErrorBox, Loading, PageHead, Panel } from '../../components/ui';
import type { WorkspaceOption } from '../../components/workspace-picker';
import { useData } from '../../hooks/use-data';
import { useAuth } from '../../lib/auth';
import { refresh } from '../../lib/events';
import { can } from '../../lib/permissions';
import { api, apiForWorkspace } from '../../services/api-client';

import { ScheduleCopy } from './schedule-copy';

interface EventOption {
  id: string;
  name: string;
  year: number;
  starts_at: string | null;
  active: boolean;
}
interface Department {
  id: string;
  name: string;
}
interface Organization {
  departments: Department[];
}
interface Version {
  id: string;
  version_number: number;
  published_at: string | null;
}
interface Policy {
  id: string;
  title: string;
  versions: Version[];
}
interface Person {
  id: string;
  display_name: string;
}

function PolicyCopy({
  source,
  target,
  policies,
}: {
  source: string;
  target: string;
  policies: Policy[];
}) {
  const [policyId, setPolicyId] = useState('');
  const [versionId, setVersionId] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const policy = policies.find((item) => item.id === policyId);
  async function copy() {
    setBusy(true);
    setMessage('');
    setError('');
    try {
      await api(`/workspaces/${target}/policies/copy`, 'POST', {
        source_workspace_id: source,
        term_id: policyId,
        version_id: versionId,
      });
      setMessage('Policy copied as an unpublished draft.');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Panel
      title="Copy a policy"
      description="The copy is a draft and needs its own publication and signatures."
    >
      <label class="field">
        Policy
        <select
          value={policyId}
          onChange={(e) => {
            const id = e.currentTarget.value;
            setPolicyId(id);
            setVersionId(policies.find((item) => item.id === id)?.versions[0]?.id || '');
          }}
        >
          <option value="">Choose a policy</option>
          {policies.map((item) => (
            <option key={item.id} value={item.id}>
              {item.title}
            </option>
          ))}
        </select>
      </label>
      <label class="field">
        Version
        <select
          value={versionId}
          disabled={!policy}
          onChange={(e) => setVersionId(e.currentTarget.value)}
        >
          <option value="">Choose a version</option>
          {policy?.versions.map((version) => (
            <option key={version.id} value={version.id}>
              Version {version.version_number} · {version.published_at ? 'Published' : 'Draft'}
            </option>
          ))}
        </select>
      </label>
      {error && <ErrorBox message={error} />}
      {message && <p role="status">{message}</p>}
      <button
        type="button"
        class="button secondary"
        disabled={busy || !policyId || !versionId}
        onClick={() => void copy()}
      >
        Copy policy
      </button>
    </Panel>
  );
}

function PersonShare({ source, target }: { source: string; target: string }) {
  const [search, setSearch] = useState('');
  const [people, setPeople] = useState<Person[]>([]);
  const [person, setPerson] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  useEffect(() => {
    let alive = true;
    setPeople([]);
    setPerson('');
    setError('');
    if (search.trim().length < 2)
      return () => {
        alive = false;
      };
    const timer = setTimeout(() => {
      void apiForWorkspace<{ items: Person[] }>(
        source,
        `/users?q=${encodeURIComponent(search.trim())}&page_size=100`,
      )
        .then((data) => {
          if (alive) setPeople(data.items);
        })
        .catch((e: Error) => {
          if (alive) setError(e.message);
        });
    }, 250);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [source, search]);
  async function share() {
    setBusy(true);
    setMessage('');
    setError('');
    try {
      const result = await api<{ added: boolean }>(`/workspaces/${target}/people/share`, 'POST', {
        source_workspace_id: source,
        user_id: person,
      });
      setMessage(
        result.added
          ? 'Person added to this workspace. Assign their role and departments in Workspace members.'
          : 'This person already belongs to this workspace.',
      );
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Panel
      title="Share a person"
      description="The same person joins both workspaces; their role and departments remain separate."
    >
      <label class="field">
        Search people
        <input
          value={search}
          onInput={(e) => setSearch(e.currentTarget.value)}
          placeholder="Enter at least two characters"
        />
      </label>
      <label class="field">
        Person
        <select value={person} onChange={(e) => setPerson(e.currentTarget.value)}>
          <option value="">Choose a person</option>
          {people.map((item) => (
            <option key={item.id} value={item.id}>
              {item.display_name}
            </option>
          ))}
        </select>
      </label>
      {error && <ErrorBox message={error} />}
      {message && <p role="status">{message}</p>}
      <button
        type="button"
        class="button secondary"
        disabled={busy || !person}
        onClick={() => void share()}
      >
        Add to workspace
      </button>
    </Panel>
  );
}

export function WorkspaceTransfer(_: { path?: string }) {
  const me = useAuth();
  const target = me.workspace_id || '';
  const allowed = can(me, 'workspace.roles.manage');
  const { data: workspaces, error: workspacesError } = useData<WorkspaceOption[]>(
    allowed ? '/workspaces' : null,
  );
  const { data: targetEvents, error: targetEventsError } = useData<EventOption[]>(
    allowed && target ? `/workspaces/${target}/events` : null,
  );
  const { data: org, error: orgError } = useData<Organization>(
    allowed ? '/organization/tree' : null,
  );
  const [source, setSource] = useState('');
  const [policies, setPolicies] = useState<Policy[]>([]);
  const [events, setEvents] = useState<EventOption[]>([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    let alive = true;
    setPolicies([]);
    setEvents([]);
    setError('');
    if (!source) {
      setLoading(false);
      return () => {
        alive = false;
      };
    }
    setLoading(true);
    void Promise.all([
      apiForWorkspace<Policy[]>(source, '/terms'),
      api<EventOption[]>(`/workspaces/${source}/events`),
    ])
      .then(([sourcePolicies, sourceEvents]) => {
        if (alive) {
          setPolicies(sourcePolicies);
          setEvents(sourceEvents);
        }
      })
      .catch((e: Error) => {
        if (alive) setError(e.message);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [source]);
  if (!allowed)
    return (
      <ErrorBox message="Sharing between workspaces is available to HR and system administrators." />
    );
  const choices = (workspaces || []).filter(
    (item) => item.id !== target && (item.role === 'hr' || item.role === 'system'),
  );
  return (
    <>
      <PageHead
        title="Share between workspaces"
        description="Copy policies and schedules, or add an existing person to this workspace."
      />
      {(workspacesError || targetEventsError || orgError || error) && (
        <ErrorBox message={workspacesError || targetEventsError || orgError || error} />
      )}
      <label class="field">
        From workspace
        <select value={source} onChange={(e) => setSource(e.currentTarget.value)}>
          <option value="">Choose a workspace</option>
          {choices.map((item) => (
            <option key={item.id} value={item.id}>
              {item.name}
            </option>
          ))}
        </select>
      </label>
      {!choices.length && <p>You need HR access to another workspace to share its data.</p>}
      {loading && <Loading />}
      {source && !loading && !error && targetEvents && org && (
        <div class="settings-grid" key={source}>
          <PolicyCopy source={source} target={target} policies={policies} />
          <ScheduleCopy
            source={source}
            target={target}
            sourceEvents={events}
            targetEvents={targetEvents}
            departments={org.departments}
          />
          <PersonShare source={source} target={target} />
        </div>
      )}
    </>
  );
}
