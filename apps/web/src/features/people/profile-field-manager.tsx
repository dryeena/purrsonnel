import { useState } from 'preact/hooks';

import { Action, ErrorBox, Form, Loading, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { uuid } from '../../lib/uuid';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

/** HR can add a field to the currently selected workspace's people directory. */
export function ProfileFieldManager() {
  const [open, setOpen] = useState(false);
  const { data: fields, error, loading } = useData<Row[]>(open ? '/profile-fields' : null);
  return (
    <>
      <button type="button" class="button secondary" onClick={() => setOpen(true)}>
        Edit profile fields
      </button>
      {open && (
        <Modal title="Profile fields and People columns" onClose={() => setOpen(false)} wide>
          <p class="modal-description">
            Choose which existing fields appear in the People table, or add a new field to this
            workspace.
          </p>
          <h3>Existing fields</h3>
          {error && <ErrorBox message={error} />}
          {loading && <Loading />}
          {!loading && !error && !fields?.length && <p class="small-note">No custom fields yet.</p>}
          <div class="setting-list">
            {fields
              ?.filter((field) => field.active)
              .map((field) => (
                <div key={field.id}>
                  <span>
                    {field.label}
                    {field.visibility !== 'personnel' && (
                      <small class="muted"> · Private field</small>
                    )}
                  </span>
                  <Action
                    ariaLabel={`${field.show_on_people_page ? 'Hide' : 'Show'} ${field.label} ${field.show_on_people_page ? 'from' : 'on'} People table`}
                    className="button secondary small-button"
                    disabled={field.visibility !== 'personnel' && !field.show_on_people_page}
                    action={async () => {
                      await api(`/profile-fields/${field.id}`, 'PATCH', {
                        show_on_people_page: !field.show_on_people_page,
                      });
                      refresh();
                    }}
                  >
                    {field.show_on_people_page ? 'Hide column' : 'Show column'}
                  </Action>
                </div>
              ))}
          </div>
          <p class="small-note">Only fields visible to personnel can appear as table columns.</p>
          <h3>Add a field</h3>
          <Form
            fields={[
              { name: 'label', label: 'Field name', required: true, maxLength: 120 },
              {
                name: 'type',
                label: 'Type',
                type: 'select',
                required: true,
                value: 'text',
                options: [
                  { value: 'text', label: 'Text entry' },
                  { value: 'single_select', label: 'Dropdown' },
                  { value: 'boolean', label: 'Yes or no' },
                  { value: 'number', label: 'Number' },
                  { value: 'date', label: 'Date' },
                ],
              },
              {
                name: 'visibility',
                label: 'Visibility',
                type: 'select',
                required: true,
                value: 'personnel',
                options: [
                  { value: 'personnel', label: 'Authorized personnel readers' },
                  { value: 'self', label: 'Self and sensitive HR' },
                  { value: 'sensitive', label: 'Self and sensitive HR only' },
                ],
              },
              {
                name: 'editable_by',
                label: 'Who may edit?',
                type: 'select',
                required: true,
                value: 'hr',
                options: [
                  { value: 'hr', label: 'HR only' },
                  { value: 'self', label: 'Self or authorized HR' },
                ],
              },
              {
                name: 'show_on_people_page',
                label: 'Show as a column on the People page',
                type: 'checkbox',
                value: true,
                help: 'Choose personnel visibility to make this field searchable.',
              },
              { name: 'choices_text', label: 'Dropdown choices, one per line', type: 'textarea' },
            ]}
            submit="Create field"
            onSubmit={async (body) => {
              const choices = String(body.choices_text || '')
                .split(/\r?\n/)
                .map((choice) => choice.trim())
                .filter(Boolean);
              delete body.choices_text;
              if (body.type === 'single_select' && !choices.length)
                throw new Error('Add at least one dropdown choice.');
              if (body.show_on_people_page && body.visibility !== 'personnel')
                throw new Error('Choose personnel visibility or turn off the People table column.');
              await api('/profile-fields', 'POST', {
                ...body,
                key: `field_${uuid().replaceAll('-', '')}`,
                choices,
              });
              setOpen(false);
              refresh();
            }}
          />
        </Modal>
      )}
    </>
  );
}
