import { useState } from 'preact/hooks';

import { Form, Modal } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';

/** HR can add a field to the currently selected workspace's people directory. */
export function ProfileFieldManager() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" class="button secondary" onClick={() => setOpen(true)}>
        Edit profile fields
      </button>
      {open && (
        <Modal title="Add a profile field" onClose={() => setOpen(false)}>
          <p class="modal-description">This field belongs to the current workspace.</p>
          <Form
            fields={[
              {
                name: 'key',
                label: 'Unique identifier',
                required: true,
                help: 'Use letters, numbers, and underscores.',
              },
              { name: 'label', label: 'Display label', required: true },
              {
                name: 'type',
                label: 'Type',
                type: 'select',
                required: true,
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
                options: [
                  { value: 'hr', label: 'HR only' },
                  { value: 'self', label: 'Self or authorized HR' },
                ],
              },
              {
                name: 'show_on_people_page',
                label: 'Show as a column on the People page',
                type: 'checkbox',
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
              await api('/profile-fields', 'POST', { ...body, choices });
              setOpen(false);
              refresh();
            }}
          />
        </Modal>
      )}
    </>
  );
}
