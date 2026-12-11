import { Form, Modal } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

export function ShiftEditor({
  copyShift,
  eventId,
  departmentId,
  org,
  departments,
  selectedStart,
  localInput,
  onClose,
  onSaved,
}: {
  copyShift: Row | null;
  eventId: string;
  departmentId: string;
  org: Row | undefined;
  departments: Row[];
  selectedStart: string;
  localInput: (date: Date) => string;
  onClose: () => void;
  onSaved: (shift: Row) => void;
}) {
  return (
    <Modal title="Add a shift" onClose={onClose}>
      <Form
        submit="Publish shift"
        fields={[
          {
            name: 'event_edition_id',
            label: 'Event',
            type: 'select',
            required: true,
            value: copyShift?.event_edition_id || eventId,
            options: org?.events.map((e: Row) => ({ value: e.id, label: e.name })),
          },
          {
            name: 'department_id',
            label: 'Department',
            type: 'select',
            required: true,
            value: copyShift?.department_id || departmentId,
            options: departments.map((d: Row) => ({ value: d.id, label: d.name })),
          },
          { name: 'title', label: 'Shift title', required: true, value: copyShift?.title },
          {
            name: 'starts_at',
            label: 'Starts',
            type: 'datetime-local',
            required: true,
            value: selectedStart,
          },
          {
            name: 'ends_at',
            label: 'Ends',
            type: 'datetime-local',
            required: true,
            value:
              copyShift && selectedStart
                ? localInput(
                    new Date(
                      new Date(selectedStart).getTime() +
                        (new Date(copyShift.ends_at).getTime() -
                          new Date(copyShift.starts_at).getTime()),
                    ),
                  )
                : selectedStart
                  ? localInput(new Date(new Date(selectedStart).getTime() + 60 * 60 * 1000))
                  : undefined,
          },
          { name: 'location_label', label: 'Location', value: copyShift?.location_label },
          {
            name: 'slots',
            label: 'Openings',
            type: 'number',
            required: true,
            value: copyShift?.slots ?? 1,
            min: 1,
            max: 200,
          },
        ]}
        onSubmit={async (b) => {
          await api('/schedules', 'POST', {
            ...b,
            starts_at: new Date(b.starts_at).toISOString(),
            ends_at: new Date(b.ends_at).toISOString(),
          });
          onSaved({ ...b });
          refresh();
        }}
      />
    </Modal>
  );
}
