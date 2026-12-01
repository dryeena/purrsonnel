import { useState } from 'preact/hooks';

import { Form, Modal } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useTableSort } from '../../hooks/use-table-sort';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

/** Review a snapshot before applying one field to selected workspace members. */
export function BulkEdit({ ids, onClose }: { ids: string[]; onClose: (applied: boolean) => void }) {
  const { data: fields } = useData<Row[]>('/profile-fields');
  const { data: organization } = useData<Row>('/organization/tree');
  const [field, setField] = useState('status');
  const [preview, setPreview] = useState<Row | null>(null);
  const [outcome, setOutcome] = useState<Row | null>(null);
  const definition = fields?.find((item) => item.id === field);
  const organizationField = field === 'primary_department_id' || field === 'personnel_level_id';
  const options =
    field === 'status'
      ? ['active', 'inactive', 'former']
      : definition?.type === 'boolean'
        ? ['Yes', 'No']
        : organizationField
          ? (field === 'primary_department_id'
              ? organization?.departments
              : organization?.levels
            )?.map((item: Row) => ({ value: item.id, label: item.name || item.label })) || []
          : definition?.choices_json || [];
  const displayValue = (value: unknown) => {
    if (organizationField) {
      return (
        options.find((option: { value: string }) => option.value === value)?.label ||
        String(value ?? '—')
      );
    }
    return String(value ?? '—');
  };
  const sortedTargets = useTableSort<Row>(preview?.targets, (row, key) =>
    key === 'before'
      ? displayValue(row.before)
      : key === 'after'
        ? displayValue(preview?.operation.value)
        : row[key],
  );
  return (
    <Modal
      title={
        outcome ? 'Bulk update results' : preview ? 'Review bulk changes' : 'Edit selected people'
      }
      onClose={() => onClose(!!outcome)}
      wide
    >
      {outcome ? (
        <p>
          {outcome.results.filter((item: Row) => item.status === 'updated').length} updated;{' '}
          {outcome.results.filter((item: Row) => item.status === 'conflict').length} conflicts.
          Close this window to refresh.
        </p>
      ) : preview ? (
        <>
          <p>
            Review {preview.count} people. Changes since this preview are reported as conflicts.
          </p>
          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  {sortedTargets.header('display_name', 'Person')}
                  {sortedTargets.header('before', 'Before')}
                  {sortedTargets.header('after', 'After')}
                </tr>
              </thead>
              <tbody>
                {sortedTargets.rows.map((person: Row) => (
                  <tr key={person.id}>
                    <td>{person.display_name}</td>
                    <td>{displayValue(person.before)}</td>
                    <td>{displayValue(preview.operation.value)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Form
            fields={[
              {
                name: 'confirmed',
                label: 'I confirm these changes',
                type: 'checkbox',
                required: true,
              },
            ]}
            submit="Apply changes"
            onSubmit={async (body) => {
              setOutcome(
                await api('/bulk-changes/execute', 'POST', {
                  preview_id: preview.id,
                  confirmed: body.confirmed,
                }),
              );
              refresh();
            }}
          />
        </>
      ) : (
        <>
          <p>
            Choose one field to update for {ids.length} selected people. Select up to 250 at a time.
          </p>
          <label class="field">
            <span>Field</span>
            <select value={field} onChange={(event) => setField(event.currentTarget.value)}>
              <option value="status">Status</option>
              <option value="primary_department_id">Primary department</option>
              <option value="personnel_level_id">Personnel level</option>
              {fields
                ?.filter((item) => item.active && item.type !== 'multi_select')
                .map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.label}
                  </option>
                ))}
            </select>
          </label>
          <Form
            key={field}
            fields={[
              {
                name: 'value',
                label: 'New value',
                required: true,
                type:
                  field === 'status' ||
                  organizationField ||
                  definition?.type === 'boolean' ||
                  definition?.type === 'single_select'
                    ? 'select'
                    : definition?.type === 'number'
                      ? 'number'
                      : definition?.type === 'date'
                        ? 'date'
                        : definition?.type === 'url'
                          ? 'url'
                          : 'text',
                options: options.map((value: string | { value: string; label: string }) =>
                  typeof value === 'string' ? { value, label: value } : value,
                ),
              },
            ]}
            submit="Preview changes"
            onSubmit={async (body) => {
              if (ids.length > 250) throw new Error('Select at most 250 people.');
              const value =
                definition?.type === 'boolean'
                  ? body.value === 'Yes'
                  : definition?.type === 'number'
                    ? Number(body.value)
                    : body.value;
              const operation = definition
                ? { field: 'profile_field', field_id: definition.id, value }
                : { field, value };
              setPreview(await api('/bulk-changes/preview', 'POST', { user_ids: ids, operation }));
            }}
          />
        </>
      )}
    </Modal>
  );
}

/** Search and select across pages from the bulk actions screen. */
export function BulkPeoplePicker({ onClose }: { onClose: () => void }) {
  const [query, setQuery] = useState('');
  const [page, setPage] = useState(1);
  const [ids, setIds] = useState<string[]>([]);
  const [editing, setEditing] = useState(false);
  const { data } = useData<Row>(`/users?q=${encodeURIComponent(query)}&page=${page}&page_size=50`);
  if (editing)
    return (
      <BulkEdit
        ids={ids}
        onClose={(applied) => {
          if (applied) onClose();
          else setEditing(false);
        }}
      />
    );
  return (
    <Modal title="Select people" onClose={onClose} wide>
      <label class="field">
        <span>Search people</span>
        <input
          value={query}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setPage(1);
          }}
        />
      </label>
      <p>{ids.length} selected</p>
      <div class="member-list">
        {data?.items.map((person: Row) => (
          <label key={person.id} class="check-field">
            <input
              type="checkbox"
              checked={ids.includes(person.id)}
              onChange={(event) =>
                setIds(
                  event.currentTarget.checked
                    ? [...ids, person.id]
                    : ids.filter((id) => id !== person.id),
                )
              }
            />
            {person.display_name}
          </label>
        ))}
      </div>
      <div class="row-actions">
        <button
          type="button"
          class="button secondary"
          disabled={page <= 1}
          onClick={() => setPage(page - 1)}
        >
          Previous
        </button>
        <span>Page {page}</span>
        <button
          type="button"
          class="button secondary"
          disabled={!data || page * 50 >= data.total}
          onClick={() => setPage(page + 1)}
        >
          Next
        </button>
        <button
          type="button"
          class="button primary"
          disabled={!ids.length || ids.length > 250}
          onClick={() => setEditing(true)}
        >
          Edit selected people
        </button>
      </div>
    </Modal>
  );
}
