import { Form, Modal } from '../../components/ui';
import { refresh } from '../../lib/events';
import { humanize } from '../../lib/text';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

function localDate(value: string | null) {
  if (!value) return '';
  const date = new Date(value);
  return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
}

export function SettingsEditDialog({
  kind,
  item,
  onClose,
  systemAdmin,
}: {
  kind: 'event' | 'level' | 'question';
  item: Row;
  onClose: () => void;
  systemAdmin: boolean;
}) {
  const fields =
    kind === 'event'
      ? [
          { name: 'name', label: 'Event name', required: true, value: item.name },
          {
            name: 'year',
            label: 'Event year',
            type: 'number',
            min: 2000,
            max: 2100,
            required: true,
            value: item.year,
          },
          {
            name: 'starts_at',
            label: 'Starts',
            type: 'datetime-local',
            value: localDate(item.starts_at),
          },
          {
            name: 'ends_at',
            label: 'Ends',
            type: 'datetime-local',
            value: localDate(item.ends_at),
          },
          { name: 'active', label: 'Active', type: 'checkbox', value: item.active },
        ]
      : kind === 'level'
        ? [
            { name: 'label', label: 'Level label', required: true, value: item.label },
            { name: 'slug', label: 'Stable identifier', required: true, value: item.slug },
            ...(systemAdmin
              ? [
                  {
                    name: 'rank',
                    label: 'Rank',
                    type: 'number',
                    min: 1,
                    max: 1000,
                    required: true,
                    value: item.rank,
                    help: 'Changing a rank can change permissions for people at this level.',
                  },
                ]
              : []),
          ]
        : [
            { name: 'key', label: 'Unique identifier', required: true, value: item.key },
            { name: 'label', label: 'Question', required: true, value: item.label },
            {
              name: 'type',
              label: 'Type',
              type: 'select',
              required: true,
              value: item.type,
              options: ['text', 'textarea', 'number', 'date', 'boolean', 'url'].map((value) => ({
                value,
                label: humanize(value),
              })),
            },
            {
              name: 'required',
              label: 'Required response',
              type: 'checkbox',
              value: item.required,
            },
            {
              name: 'sensitive',
              label: 'Restrict this answer to sensitive-data access',
              type: 'checkbox',
              value: item.sensitive,
            },
          ];
  return (
    <Modal
      title={`Edit ${kind === 'level' ? 'personnel level' : kind === 'event' ? 'event' : 'default question'}`}
      onClose={onClose}
    >
      {kind === 'question' && (
        <p>
          Changes apply to new postings; existing application forms keep their original questions.
        </p>
      )}
      <Form
        fields={fields}
        submit="Save changes"
        onCancel={onClose}
        onSubmit={async (body) => {
          if (kind === 'event') {
            body.starts_at = body.starts_at ? new Date(body.starts_at).toISOString() : null;
            body.ends_at = body.ends_at ? new Date(body.ends_at).toISOString() : null;
          }
          if (kind === 'level' && !systemAdmin) body.rank = item.rank;
          await api(
            `/${kind === 'event' ? 'events' : kind === 'level' ? 'levels' : 'default-questions'}/${item.id}`,
            'PATCH',
            body,
          );
          onClose();
          refresh();
        }}
      />
    </Modal>
  );
}
