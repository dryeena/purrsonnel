import { useState } from 'preact/hooks';

import { ErrorBox, Loading, Modal, PageHead } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useAuth } from '../../lib/auth';
import { refresh } from '../../lib/events';
import { can } from '../../lib/permissions';
import { api } from '../../services/api-client';

import { CreatePerson } from './create-person';
import { CreateWorkspace } from './create-workspace';

interface Member {
  user_id: string;
  display_name: string;
  email: string | null;
  role: 'member' | 'hr';
  status: 'pending_identity' | 'active' | 'inactive' | 'former';
  personnel_level_id: string | null;
  primary_department_id: string | null;
  volunteer_eligible: boolean;
  departments: string[];
}

interface Organization {
  departments: { id: string; name: string }[];
  levels: { id: string; label: string }[];
}

function MemberEditor({
  member,
  workspace,
  org,
  close,
}: {
  member: Member;
  workspace: string;
  org: Organization;
  close: () => void;
}) {
  const [role, setRole] = useState(member.role);
  const [status, setStatus] = useState(member.status);
  const [level, setLevel] = useState(member.personnel_level_id || '');
  const [volunteer, setVolunteer] = useState(member.volunteer_eligible);
  const [departments, setDepartments] = useState(member.departments);
  const [primary, setPrimary] = useState(member.primary_department_id || '');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const base = `/workspaces/${workspace}/members/${member.user_id}`;

  async function save(path: string, body: unknown) {
    setBusy(true);
    setError('');
    setMessage('');
    try {
      await api(path, 'PUT', body);
      setMessage('Saved.');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={`Workspace membership · ${member.display_name}`} onClose={close}>
      {error && <ErrorBox message={error} />}
      {message && <p role="status">{message}</p>}
      <section>
        <h3>Workspace HR access</h3>
        <p class="small-note">
          Enabling HR sets at least the HR personnel rank. Ordinary permissions follow rank; turning
          off HR administration does not change the personnel level.
        </p>
        <label class="check-field">
          <input
            type="checkbox"
            checked={role === 'hr'}
            onChange={(event) => setRole(event.currentTarget.checked ? 'hr' : 'member')}
          />
          Allow HR administration in this workspace
        </label>
        <button
          type="button"
          class="button secondary"
          disabled={busy}
          onClick={() => void save(`${base}/role`, { role })}
        >
          Save HR access
        </button>
      </section>
      <section>
        <h3>Staff and volunteer status</h3>
        <label class="field">
          Status
          <select
            value={status}
            onChange={(e) => setStatus(e.currentTarget.value as Member['status'])}
          >
            <option value="pending_identity">Pending identity</option>
            <option value="active">Active</option>
            <option value="inactive">Inactive</option>
            <option value="former">Former</option>
          </select>
        </label>
        <label class="field">
          Personnel level
          <select
            value={level}
            onChange={(e) => {
              setLevel(e.currentTarget.value);
              if (e.currentTarget.value) setVolunteer(false);
            }}
          >
            <option value="">No staff level</option>
            {org.levels.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={volunteer}
            disabled={!!level}
            onChange={(e) => setVolunteer(e.currentTarget.checked)}
          />{' '}
          Volunteer eligible
        </label>
        <div>
          <button
            type="button"
            class="button secondary"
            disabled={busy}
            onClick={() =>
              void save(base, {
                status,
                personnel_level_id: level || null,
                volunteer_eligible: volunteer,
              })
            }
          >
            Save status
          </button>
        </div>
      </section>
      <section>
        <h3>Departments</h3>
        <div class="setting-list">
          {org.departments.map((department) => (
            <label key={department.id}>
              <input
                type="checkbox"
                checked={departments.includes(department.id)}
                onChange={(e) => {
                  const checked = e.currentTarget.checked;
                  setDepartments((current) =>
                    checked
                      ? [...current, department.id]
                      : current.filter((id) => id !== department.id),
                  );
                  if (!checked && primary === department.id) setPrimary('');
                }}
              />{' '}
              {department.name}
            </label>
          ))}
        </div>
        <label class="field">
          Primary department
          <select value={primary} onChange={(e) => setPrimary(e.currentTarget.value)}>
            <option value="">None</option>
            {org.departments
              .filter((department) => departments.includes(department.id))
              .map((department) => (
                <option key={department.id} value={department.id}>
                  {department.name}
                </option>
              ))}
          </select>
        </label>
        <button
          type="button"
          class="button secondary"
          disabled={busy}
          onClick={() =>
            void save(`${base}/departments`, {
              department_ids: departments,
              primary_department_id: primary || null,
            })
          }
        >
          Save departments
        </button>
      </section>
    </Modal>
  );
}

export function WorkspaceMembers(_: { path?: string }) {
  const me = useAuth();
  const workspace = me.workspace_id || '';
  const allowed = can(me, 'workspace.roles.manage');
  const {
    data: members,
    error,
    loading,
  } = useData<Member[]>(allowed && workspace ? `/workspaces/${workspace}/members` : null);
  const { data: org } = useData<Organization>(allowed ? '/organization/tree' : null);
  const [search, setSearch] = useState('');
  const [sort, setSort] =
    useState<keyof Pick<Member, 'display_name' | 'status' | 'role'>>('display_name');
  const [descending, setDescending] = useState(false);
  const [selected, setSelected] = useState<Member | null>(null);
  if (!allowed)
    return (
      <ErrorBox message="Workspace membership is available to HR and system administrators." />
    );
  const shown = (members || [])
    .filter((member) =>
      `${member.display_name} ${member.email || ''}`.toLowerCase().includes(search.toLowerCase()),
    )
    .slice()
    .sort((a, b) => String(a[sort]).localeCompare(String(b[sort])) * (descending ? -1 : 1));
  const header = (key: typeof sort, label: string) => (
    <th scope="col" aria-sort={sort === key ? (descending ? 'descending' : 'ascending') : 'none'}>
      <button
        type="button"
        class="table-sort"
        onClick={() => {
          setDescending(key === sort ? !descending : false);
          setSort(key);
        }}
      >
        {label} <span aria-hidden="true">{sort === key ? (descending ? '↓' : '↑') : '↕'}</span>
      </button>
    </th>
  );
  return (
    <>
      <PageHead
        title="Workspace members"
        description="Manage roles and team assignments for this workspace."
      />
      {me.user.is_system_admin && <CreateWorkspace />}
      <CreatePerson workspace={workspace} />
      <label class="field">
        Search members
        <input value={search} onInput={(event) => setSearch(event.currentTarget.value)} />
      </label>
      {error && <ErrorBox message={error} />}
      {loading && <Loading />}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              {header('display_name', 'Person')}
              {header('role', 'HR access')}
              {header('status', 'Status')}
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((member) => (
              <tr key={member.user_id}>
                <td>{member.display_name}</td>
                <td>{member.role === 'hr' ? 'Yes' : 'No'}</td>
                <td>{member.status.replaceAll('_', ' ')}</td>
                <td>
                  <button type="button" class="text-link" onClick={() => setSelected(member)}>
                    Edit membership
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {selected && org && (
        <MemberEditor
          key={selected.user_id}
          member={selected}
          workspace={workspace}
          org={org}
          close={() => setSelected(null)}
        />
      )}
    </>
  );
}
