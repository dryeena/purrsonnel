import { useState } from 'preact/hooks';

import { ErrorBox, Form, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

export function HiringApprovalSettings() {
  const { data: settings } = useData<Row>('/hiring/approval-settings');
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState('');
  const [personId, setPersonId] = useState('');
  const { data: people, error } = useData<Row>(
    open && settings?.can_manage
      ? `/users?status=active&page_size=100&q=${encodeURIComponent(search)}`
      : null,
  );
  if (!settings?.can_manage) return null;
  const current = settings.authorizations.find((entry: Row) => entry.user_id === personId);
  return (
    <>
      <button type="button" class="button secondary" onClick={() => setOpen(true)}>
        Hiring approval settings
      </button>
      {open && (
        <Modal title="Hiring approval settings" onClose={() => setOpen(false)} wide>
          <p>
            When enabled, HR must authorize each staff member before they can perform the action.
            Existing rank permissions still apply.
          </p>
          <Form
            key={`${settings.require_interview_approval}:${settings.require_hiring_approval}`}
            fields={[
              {
                name: 'require_interview_approval',
                label: 'Require HR authorization to schedule interviews',
                type: 'checkbox',
                value: settings.require_interview_approval,
              },
              {
                name: 'require_hiring_approval',
                label: 'Require HR authorization to approve applications',
                type: 'checkbox',
                value: settings.require_hiring_approval,
              },
            ]}
            submit="Save approval settings"
            onSubmit={async (values) => {
              await api('/hiring/approval-settings', 'PUT', values);
              refresh();
            }}
          />
          <h3>Authorize a staff member</h3>
          <label class="field">
            Find a person
            <input
              value={search}
              onInput={(event) => setSearch(event.currentTarget.value)}
              placeholder="Search by name"
            />
          </label>
          {error && <ErrorBox message={error} />}
          <label class="field">
            Staff member
            <select value={personId} onChange={(event) => setPersonId(event.currentTarget.value)}>
              <option value="">Choose a person</option>
              {people?.items
                .filter((person: Row) => person.personnel_level_id)
                .map((person: Row) => (
                  <option value={person.id} key={person.id}>
                    {person.display_name}
                  </option>
                ))}
            </select>
          </label>
          {personId && (
            <Form
              key={`${personId}:${current?.can_schedule_interviews}:${current?.can_approve_applications}`}
              fields={[
                {
                  name: 'can_schedule_interviews',
                  label: 'Authorized to schedule interviews',
                  type: 'checkbox',
                  value: current?.can_schedule_interviews || false,
                },
                {
                  name: 'can_approve_applications',
                  label: 'Authorized to approve applications',
                  type: 'checkbox',
                  value: current?.can_approve_applications || false,
                },
              ]}
              submit="Save authorization"
              onSubmit={async (values) => {
                await api(`/hiring/authorizations/${personId}`, 'PUT', values);
                refresh();
              }}
            />
          )}
          {settings.authorizations.length > 0 && (
            <>
              <h3>Current authorizations</h3>
              <ul>
                {settings.authorizations
                  .filter(
                    (entry: Row) => entry.can_schedule_interviews || entry.can_approve_applications,
                  )
                  .map((entry: Row) => (
                    <li key={entry.user_id}>
                      {entry.display_name}:{' '}
                      {[
                        entry.can_schedule_interviews && 'interviews',
                        entry.can_approve_applications && 'application approvals',
                      ]
                        .filter(Boolean)
                        .join(', ')}
                    </li>
                  ))}
              </ul>
            </>
          )}
        </Modal>
      )}
    </>
  );
}
