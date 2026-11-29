import { useState } from 'preact/hooks';

import { Form, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

function localDateTime(date: Date) {
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Open from an application or from the general interview calendar. */
export function ScheduleInterview({
  application,
  onClose,
}: {
  application?: Row;
  onClose: () => void;
}) {
  const [panel, setPanel] = useState<string[]>([]);
  const [search, setSearch] = useState('');
  const [start] = useState(() => new Date(Math.ceil((Date.now() + 1) / 1_800_000) * 1_800_000));
  const { data: people } = useData<Row>(`/users?q=${encodeURIComponent(search)}&page_size=100`);
  const { data: applications } = useData<Row[]>(application ? null : '/applications?page_size=100');
  const choices = application
    ? [application]
    : applications?.filter((item) =>
        ['submitted', 'screening', 'interviewing'].includes(item.status),
      );
  return (
    <Modal title="Schedule an interview" onClose={onClose} wide>
      <div class="detail-section">
        <h3>Interview panel</h3>
        <p class="muted">
          Choose one or more people with interview decision permission in this department.
        </p>
        <label class="field">
          <span>Find a panel member</span>
          <input value={search} onInput={(event) => setSearch(event.currentTarget.value)} />
        </label>
        <p class="small-note">{panel.length} selected</p>
        <div class="checkbox-grid">
          {people?.items.map((person: Row) => (
            <label key={person.id} class="check-field">
              <input
                type="checkbox"
                checked={panel.includes(person.id)}
                onChange={(event) =>
                  setPanel(
                    event.currentTarget.checked
                      ? [...panel, person.id]
                      : panel.filter((id) => id !== person.id),
                  )
                }
              />
              {person.display_name}
            </label>
          ))}
        </div>
      </div>
      <Form
        fields={[
          {
            name: 'application_id',
            label: 'Application',
            type: 'select',
            required: true,
            value: application?.id,
            options: choices?.map((item) => ({
              value: item.id,
              label: `${item.applicant_name} · ${item.position}`,
            })),
          },
          {
            name: 'scheduled_start_at',
            label: 'Start (your device timezone)',
            type: 'datetime-local',
            required: true,
            value: localDateTime(start),
          },
          {
            name: 'scheduled_end_at',
            label: 'End (your device timezone)',
            type: 'datetime-local',
            required: true,
            value: localDateTime(new Date(start.getTime() + 30 * 60_000)),
          },
          {
            name: 'timezone',
            label: 'Display timezone (IANA)',
            required: true,
            value: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
          },
          { name: 'location_label', label: 'Location', required: true },
          { name: 'location_url', label: 'HTTPS meeting link', type: 'url' },
        ]}
        submit="Schedule interview"
        onSubmit={async (body) => {
          if (!panel.length) throw new Error('Choose at least one interview panel member.');
          await api('/interviews', 'POST', {
            ...body,
            scheduled_start_at: new Date(body.scheduled_start_at).toISOString(),
            scheduled_end_at: new Date(body.scheduled_end_at).toISOString(),
            location_url: body.location_url || null,
            panel,
          });
          refresh();
          onClose();
        }}
      />
    </Modal>
  );
}
