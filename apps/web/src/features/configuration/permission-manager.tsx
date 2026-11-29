import { Action, Badge, Form, Icon, Panel } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { humanize } from '../../lib/text';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

/** Permissions use a minimum rank belonging to a workspace personnel level. */
export function PermissionManager() {
  const { data, error } = useData<Row>('/permission-grants');
  const { data: org } = useData<Row>('/organization/tree');
  const { data: thresholds } = useData<Row[]>('/permission-thresholds');
  return (
    <Panel
      title="Permissions by personnel rank"
      description="Choose the minimum personnel level for each permission."
    >
      <p class="small-note">
        Active people at or above the selected rank receive the permission in this workspace. System
        administrator access is managed separately.
      </p>
      <Form
        fields={[
          {
            name: 'permission',
            label: 'Permission',
            type: 'select',
            required: true,
            options: data?.permissions
              .filter((permission: string) => permission !== 'settings.manage')
              .map((permission: string) => ({ value: permission, label: humanize(permission) })),
          },
          {
            name: 'minimum_rank',
            label: 'Minimum personnel level',
            type: 'select',
            options: org?.levels.map((level: Row) => ({
              value: String(level.rank),
              label: `${level.label} · rank ${level.rank}`,
            })),
            help: 'Leave blank to remove the rank-based permission.',
          },
        ]}
        submit="Save permission"
        onSubmit={async (body) => {
          await api('/permission-thresholds', 'PUT', {
            permission: body.permission,
            minimum_rank: body.minimum_rank ? Number(body.minimum_rank) : null,
          });
          refresh();
        }}
      />
      <div class="setting-list">
        {thresholds?.map((threshold) => {
          const level = org?.levels.find((item: Row) => item.rank === threshold.minimum_rank);
          return (
            <div key={threshold.permission}>
              <span>{humanize(threshold.permission)}</span>
              <Badge>
                {level?.label || 'Custom threshold'} · rank {threshold.minimum_rank} and above
              </Badge>
            </div>
          );
        })}
      </div>
      {error && <p class="error-box">{error}</p>}
      {!!data?.items.length && (
        <>
          <h3>Existing individual exceptions</h3>
          <p class="small-note">These existing grants still apply until revoked.</p>
          <div class="permission-list">
            {data.items.map((grant: Row) => (
              <div key={grant.id}>
                <div>
                  <strong>{grant.display_name}</strong>
                  <small>{humanize(grant.permission)}</small>
                </div>
                <Badge>{grant.scope_type}</Badge>
                <Action
                  className="icon-button"
                  action={async () => {
                    await api(`/permission-grants/${grant.id}`, 'DELETE');
                    refresh();
                  }}
                >
                  <Icon name="close" size={14} />
                  <span class="sr-only">
                    Revoke {humanize(grant.permission)} from {grant.display_name}
                  </span>
                </Action>
              </div>
            ))}
          </div>
        </>
      )}
    </Panel>
  );
}
