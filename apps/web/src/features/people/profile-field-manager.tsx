import { useState } from 'preact/hooks';

import { Action, ErrorBox, Form, Loading, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { uuid } from '../../lib/uuid';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

/** HR can add a field to the currently selected workspace's people directory. */
export function ProfileFieldManager({ field }: { field?: Row }) {
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Row | null>(null);
  const { data: fields, error, loading } = useData<Row[]>(open ? '/profile-fields' : null);
  return (
    <>
      <button
        type="button"
        class="button secondary"
        onClick={() => {
          setEditing(field || null);
          setOpen(true);
        }}
      >
        {field ? `Edit ${field.label}` : 'Edit profile fields'}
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
                  <button
                    type="button"
                    class="button secondary small-button"
                    aria-label={`Edit ${field.label}`}
                    onClick={() => setEditing(field)}
                  >
                    Edit
                  </button>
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
          {editing && (
            <section aria-label={`Edit ${editing.label}`}>
              <h3>Edit {editing.label}</h3>
              <p class="small-note">
                Existing answers must fit the selected type, choices, and length.
              </p>
              <Form
                key={editing.id}
                fields={[
                  {
                    name: 'key',
                    label: 'Field identifier',
                    required: true,
                    maxLength: 60,
                    value: editing.key,
                  },
                  {
                    name: 'label',
                    label: 'Field name',
                    required: true,
                    maxLength: 120,
                    value: editing.label,
                  },
                  {
                    name: 'type',
                    label: 'Type',
                    type: 'select',
                    required: true,
                    value: editing.type,
                    options: [
                      { value: 'text', label: 'Text entry' },
                      { value: 'single_select', label: 'Dropdown' },
                      { value: 'multi_select', label: 'Multiple choices' },
                      { value: 'boolean', label: 'Yes or no' },
                      { value: 'number', label: 'Number' },
                      { value: 'date', label: 'Date' },
                      { value: 'url', label: 'Web address' },
                    ],
                  },
                  {
                    name: 'max_length',
                    label: 'Maximum text length',
                    type: 'number',
                    min: 1,
                    max: 10000,
                    value: editing.validation_json?.max_length || 4000,
                    required: true,
                  },
                  {
                    name: 'visibility',
                    label: 'Visibility',
                    type: 'select',
                    required: true,
                    value: editing.visibility,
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
                    value: editing.editable_by,
                    options: [
                      { value: 'hr', label: 'HR only' },
                      { value: 'self', label: 'Self or authorized HR' },
                    ],
                  },
                  {
                    name: 'show_on_people_page',
                    label: 'Show as a column on the People page',
                    type: 'checkbox',
                    value: editing.show_on_people_page,
                  },
                  {
                    name: 'choices_text',
                    label: 'Dropdown choices, one per line',
                    type: 'textarea',
                    value: (editing.choices_json || []).join('\n'),
                  },
                ]}
                submit="Save field"
                onCancel={() => setEditing(null)}
                onSubmit={async (body) => {
                  if (body.show_on_people_page && body.visibility !== 'personnel')
                    throw new Error(
                      'Choose personnel visibility or turn off the People table column.',
                    );
                  if ('choices_text' in body) {
                    body.choices = String(body.choices_text)
                      .split(/\r?\n/)
                      .map((choice) => choice.trim())
                      .filter(Boolean);
                    delete body.choices_text;
                    if (
                      ['single_select', 'multi_select'].includes(body.type) &&
                      !body.choices.length
                    )
                      throw new Error('Add at least one dropdown choice.');
                  }
                  await api(`/profile-fields/${editing.id}`, 'PATCH', body);
                  setEditing(null);
                  refresh();
                }}
              />
            </section>
          )}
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
