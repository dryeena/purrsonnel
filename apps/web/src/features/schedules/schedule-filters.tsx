import type { Row } from '../../types/api';

export function ScheduleFilters({
  events,
  departments,
  eventId,
  departmentId,
  view,
  canManage,
  onEvent,
  onDepartment,
  onView,
}: {
  events: Row[];
  departments: Row[];
  eventId: string;
  departmentId: string;
  view: string;
  canManage: boolean;
  onEvent: (id: string) => void;
  onDepartment: (id: string) => void;
  onView: (view: string) => void;
}) {
  return (
    <>
      <label class="field">
        Event
        <select value={eventId} onChange={(event) => onEvent(event.currentTarget.value)}>
          <option value="">All active events</option>
          {events.map((event) => (
            <option key={event.id} value={event.id}>
              {event.name}
            </option>
          ))}
        </select>
      </label>
      <label class="field">
        Schedule view
        <select value={view} onChange={(event) => onView(event.currentTarget.value)}>
          <option value="mine">My schedule</option>
          <option value="openings">Available openings</option>
          {canManage && <option value="department">Department schedule</option>}
        </select>
      </label>
      {view !== 'mine' && (
        <label class="field">
          Department schedule
          <select
            value={departmentId}
            onChange={(event) => onDepartment(event.currentTarget.value)}
          >
            <option value="">All departments</option>
            {departments.map((department) => (
              <option key={department.id} value={department.id}>
                {department.name}
              </option>
            ))}
          </select>
        </label>
      )}
    </>
  );
}
