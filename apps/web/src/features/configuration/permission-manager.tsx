import { useState } from 'preact/hooks';

import { Action, Badge, Form, Icon, Panel } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { humanize } from '../../lib/text';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

export function PermissionManager() {
  const { data, error } = useData<Row>('/permission-grants');
  const { data: org } = useData<Row>('/organization/tree');
  const { data: thresholds } = useData<Row[]>('/permission-thresholds');
  const [open, setOpen] = useState(false);
  const [scope, setScope] = useState('global');
  const [personSearch, setPersonSearch] = useState('');
  const { data: people } = useData<Row>(
    open ? `/users?q=${encodeURIComponent(personSearch)}&page_size=100` : null,
  );
  return (
    <Panel
      title="Permission assignments"
      description="Configure minimum levels and individual permission grants."
      action={
        <button type="button" class="text-link" onClick={() => setOpen(!open)}>
          + Grant permission
        </button>
      }
    >
      <h3>Minimum level for a permission</h3>
      <p class="small-note">
        A minimum level grants this permission globally to active people at or above that number.
        Individual grants still apply.
      </p>
      <Form
        fields={[
          {
            name: 'permission',
            label: 'Permission',
            type: 'select',
            required: true,
            options: data?.permissions
              .filter((p: string) => p !== 'settings.manage')
              .map((p: string) => ({ value: p, label: humanize(p) })),
          },
          {
            name: 'minimum_rank',
            label: 'Minimum level number (leave blank to remove)',
            type: 'number',
            min: 1,
            max: 1000,
          },
        ]}
        submit="Save minimum level"
        onSubmit={async (b) => {
          await api('/permission-thresholds', 'PUT', b);
          refresh();
        }}
      />
      {thresholds?.map((t) => (
        <p key={t.permission}>
          {humanize(t.permission)}: {t.minimum_rank}
        </p>
      ))}
      {error && <p class="error-box">{error}</p>}
      {open && (
        <div class="setting-content">
          <label class="field">
            <span>Search people</span>
            <input
              value={personSearch}
              onInput={(event) => setPersonSearch(event.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>Scope</span>
            <select value={scope} onChange={(e) => setScope(e.currentTarget.value)}>
              <option value="global">Global</option>
              <option value="department">Department</option>
              <option value="division">Division</option>
            </select>
          </label>
          <Form
            key={scope}
            fields={[
              {
                name: 'user_id',
                label: 'Person',
                type: 'select',
                required: true,
                options: people?.items.map((person: Row) => ({
                  value: person.id,
                  label: person.display_name,
                })),
              },
              {
                name: 'permission',
                label: 'Permission',
                type: 'select',
                required: true,
                options: data?.permissions.map((p: string) => ({ value: p, label: humanize(p) })),
              },
              ...(scope === 'global'
                ? []
                : [
                    {
                      name: 'scope_id',
                      label: scope === 'department' ? 'Department' : 'Division',
                      type: 'select',
                      required: true,
                      options: org?.[scope === 'department' ? 'departments' : 'divisions'].map(
                        (d: Row) => ({ value: d.id, label: d.name }),
                      ),
                    },
                  ]),
            ]}
            submit="Grant permission"
            onSubmit={async (b) => {
              await api('/permission-grants', 'POST', {
                ...b,
                scope_type: scope,
                scope_id: b.scope_id || null,
              });
              setOpen(false);
              refresh();
            }}
          />
        </div>
      )}
      <div class="permission-list">
        {data?.items.map((g: Row) => (
          <div key={g.id}>
            <div>
              <strong>{g.display_name}</strong>
              <small>{humanize(g.permission)}</small>
            </div>
            <Badge>{g.scope_type}</Badge>
            <Action
              className="icon-button"
              action={async () => {
                await api(`/permission-grants/${g.id}`, 'DELETE');
                refresh();
              }}
            >
              <Icon name="close" size={14} />
              <span class="sr-only">
                Revoke {humanize(g.permission)} from {g.display_name}
              </span>
            </Action>
          </div>
        ))}
      </div>
    </Panel>
  );
}
