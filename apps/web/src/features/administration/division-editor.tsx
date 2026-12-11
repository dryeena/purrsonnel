import { useState } from 'preact/hooks';

import { ErrorBox, Form, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

export function DivisionEditor({ division, onClose }: { division: Row; onClose: () => void }) {
  const [search, setSearch] = useState('');
  const { data, error } = useData<Row>(
    `/users?page_size=100&status=active&q=${encodeURIComponent(search)}`,
  );
  const people = data?.items || [];
  const options = people.map((person: Row) => ({ value: person.id, label: person.display_name }));
  if (
    division.lead_user_id &&
    !options.some((person: Row) => person.value === division.lead_user_id)
  ) {
    options.unshift({ value: division.lead_user_id, label: division.lead_name || 'Current head' });
  }
  return (
    <Modal title={`Edit ${division.name}`} onClose={onClose}>
      <label class="field">
        Find a division head
        <input
          value={search}
          onInput={(event) => setSearch(event.currentTarget.value)}
          placeholder="Search people"
        />
      </label>
      {error && <ErrorBox message={error} />}
      <Form
        fields={[
          { name: 'name', label: 'Division name', required: true, value: division.name },
          {
            name: 'description',
            label: 'Description',
            type: 'textarea',
            value: division.description,
          },
          {
            name: 'lead_user_id',
            label: 'Division head',
            type: 'select',
            value: division.lead_user_id || '',
            options,
          },
        ]}
        onCancel={onClose}
        submit="Save division"
        onSubmit={async (values) => {
          if (!values.lead_user_id) {
            delete values.lead_user_id;
            values.clear_lead = true;
          }
          await api(`/divisions/${division.id}`, 'PATCH', values);
          onClose();
          refresh();
        }}
      />
    </Modal>
  );
}
