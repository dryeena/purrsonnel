import { Fragment } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { Action, Empty, ErrorBox, Form, Icon, Loading, Modal, PageHead } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useAuth } from '../../lib/auth';
import { date } from '../../lib/date';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

import { ScheduleFilters } from './schedule-filters';
import { ShiftEditor } from './shift-editor';
export function Schedules(_: { path?: string }) {
  const me = useAuth(),
    [eventId, setEventId] = useState(''),
    [departmentId, setDepartmentId] = useState(me.user.primary_department_id || ''),
    [view, setView] = useState(
      me.grants.some((grant) => grant.permission === 'people.edit') ? 'department' : 'mine',
    ),
    [add, setAdd] = useState(false),
    [week, setWeek] = useState(() => {
      const d = new Date();
      d.setHours(0, 0, 0, 0);
      d.setDate(d.getDate() - d.getDay());
      return d;
    }),
    [selectedStart, setSelectedStart] = useState(''),
    [lastShift, setLastShift] = useState<Row | null>(null),
    [copyShift, setCopyShift] = useState<Row | null>(null),
    [selectedShift, setSelectedShift] = useState<Row | null>(null),
    [assign, setAssign] = useState<Row | null>(null);
  const { data: org } = useData<Row>('/organization/tree'),
    { data, error, loading } = useData<Row[]>(
      '/schedules' + (eventId ? '?event_id=' + eventId : ''),
    );
  const { data: people } = useData<Row[]>(
    assign ? '/schedules/staff?department_id=' + assign.department_id : null,
  );
  const positionedEvent = useRef('');
  const hasManagement = me.grants.some((grant) => grant.permission === 'people.edit');
  const primaryDepartment = me.user.primary_department_id;
  useEffect(() => {
    setDepartmentId(primaryDepartment || '');
    setView(hasManagement ? 'department' : 'mine');
    setEventId('');
    positionedEvent.current = '';
  }, [me.workspace_id, primaryDepartment, hasManagement]);
  useEffect(() => {
    if (!eventId || positionedEvent.current === eventId) return;
    const event = org?.events.find((entry: Row) => entry.id === eventId);
    const firstShift = data
      ?.filter((shift) => shift.event_edition_id === eventId)
      .map((shift) => shift.starts_at)
      .sort()[0];
    const startValue = event?.starts_at || firstShift;
    if (startValue) {
      const start = new Date(startValue);
      start.setHours(0, 0, 0, 0);
      if (event?.starts_at) start.setDate(start.getDate() - 1);
      setWeek(start);
      positionedEvent.current = eventId;
    }
  }, [eventId, org, data]);
  const visibleShifts = data?.filter((shift) => {
    if (view === 'mine') return shift.claimed_by_me;
    if (departmentId && shift.department_id !== departmentId) return false;
    return view !== 'openings' || shift.assigned_count < shift.slots;
  });
  const departments =
    org?.departments.filter((d: Row) =>
      me.grants.some(
        (g) =>
          g.permission === 'people.edit' &&
          (g.scope_type === 'global' ||
            (g.scope_type === 'department' && g.scope_id === d.id) ||
            (g.scope_type === 'division' && g.scope_id === d.division_id)),
      ),
    ) || [];
  const days = Array.from({ length: 7 }, (_, i) => {
    const d = new Date(week);
    d.setDate(d.getDate() + i);
    return d;
  });
  const localInput = (d: Date) =>
    [
      d.getFullYear(),
      String(d.getMonth() + 1).padStart(2, '0'),
      String(d.getDate()).padStart(2, '0'),
    ].join('-') +
    'T' +
    String(d.getHours()).padStart(2, '0') +
    ':' +
    String(d.getMinutes()).padStart(2, '0');
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const colors = [
    '#704581',
    '#276a87',
    '#a34c36',
    '#487b4a',
    '#8c5e12',
    '#a33f69',
    '#5261a4',
    '#13796d',
    '#945e88',
    '#7b643f',
    '#4d7090',
    '#a34d52',
  ];
  const departmentColor = (id: string) => {
    let hash = 0;
    for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
    return colors[hash % colors.length];
  };
  return (
    <>
      <PageHead
        eyebrow="THE WEEKEND AT A GLANCE"
        title="Schedules"
        description="Plan coverage, share openings, and see where everyone needs to be."
      >
        {departments.length > 0 && (
          <button
            type="button"
            class="button primary"
            onClick={() => {
              setSelectedStart('');
              setCopyShift(null);
              setAdd(true);
            }}
          >
            <Icon name="plus" size={16} /> Add shift
          </button>
        )}
      </PageHead>
      <ScheduleFilters
        events={org?.events || []}
        departments={org?.departments || []}
        eventId={eventId}
        departmentId={departmentId}
        view={view}
        canManage={departments.length > 0}
        onEvent={(id) => {
          positionedEvent.current = '';
          setEventId(id);
        }}
        onDepartment={setDepartmentId}
        onView={setView}
      />
      <section class="schedule-calendar" aria-label="Weekly shift calendar">
        {departments.length > 0 && (
          <p class="small-note">
            Hold Shift while selecting a time to copy your last created shift.
          </p>
        )}
        <div class="schedule-calendar-header">
          <button
            type="button"
            class="button secondary"
            onClick={() => {
              const today = new Date();
              today.setHours(0, 0, 0, 0);
              today.setDate(today.getDate() - today.getDay());
              setWeek(today);
            }}
          >
            Today
          </button>
          <button
            type="button"
            class="button secondary"
            onClick={() =>
              setWeek(new Date(week.getFullYear(), week.getMonth(), week.getDate() - 7))
            }
          >
            Previous week
          </button>
          <strong>
            {days[0].toLocaleDateString()} – {days[6].toLocaleDateString()}
          </strong>
          <button
            type="button"
            class="button secondary"
            onClick={() =>
              setWeek(new Date(week.getFullYear(), week.getMonth(), week.getDate() + 7))
            }
          >
            Next week
          </button>
        </div>
        <div class="schedule-calendar-scroll">
          <div class="schedule-calendar-grid">
            <span>Time</span>
            {days.map((d) => (
              <strong
                key={d.toISOString()}
                class={d.toDateString() === new Date().toDateString() ? 'schedule-today' : ''}
              >
                <span>{d.toLocaleDateString(undefined, { weekday: 'short' })}</span>
                <b>{d.getDate()}</b>
              </strong>
            ))}
            {Array.from({ length: 48 }, (_, i) => i).map((interval) => (
              <Fragment key={interval}>
                <span key={'interval-' + interval}>
                  {Math.floor(interval / 2) % 12 || 12}:{interval % 2 ? '30' : '00'}{' '}
                  {interval < 24 ? 'AM' : 'PM'}
                </span>
                {days.map((day) => {
                  const slot = new Date(day);
                  slot.setHours(Math.floor(interval / 2), (interval % 2) * 30);
                  const shifts =
                    visibleShifts?.filter((s) => {
                      const starts = new Date(s.starts_at);
                      return (
                        starts.getFullYear() === slot.getFullYear() &&
                        starts.getMonth() === slot.getMonth() &&
                        starts.getDate() === slot.getDate() &&
                        starts.getHours() === slot.getHours() &&
                        Math.floor(starts.getMinutes() / 30) === interval % 2
                      );
                    }) || [];
                  return (
                    <div class="schedule-slot" key={localInput(slot)}>
                      {shifts.map((s) => (
                        <button
                          type="button"
                          key={s.id}
                          class="schedule-slot-shift"
                          style={{
                            borderLeftColor: departmentColor(s.department_id || s.department || ''),
                            backgroundColor:
                              departmentColor(s.department_id || s.department || '') + '22',
                          }}
                          onClick={() => setSelectedShift(s)}
                        >
                          <strong>{s.title}</strong>
                          <small>{s.department}</small>
                          <small>
                            {new Date(s.starts_at).toLocaleTimeString([], {
                              hour: 'numeric',
                              minute: '2-digit',
                            })}{' '}
                            –{' '}
                            {new Date(s.ends_at).toLocaleTimeString([], {
                              hour: 'numeric',
                              minute: '2-digit',
                            })}
                          </small>
                        </button>
                      ))}
                      {departments.length > 0 && (
                        <button
                          type="button"
                          aria-label={'Add shift ' + slot.toLocaleString()}
                          onClick={(event) => {
                            setSelectedStart(localInput(slot));
                            setCopyShift(event.shiftKey ? lastShift : null);
                            setAdd(true);
                          }}
                        >
                          +
                        </button>
                      )}
                    </div>
                  );
                })}
              </Fragment>
            ))}
          </div>
        </div>
      </section>
      {selectedShift && (
        <Modal title={selectedShift.title} onClose={() => setSelectedShift(null)}>
          <p>
            {selectedShift.department} · {selectedShift.event}
          </p>
          <p>
            {date(selectedShift.starts_at, true, timezone)} –{' '}
            {date(selectedShift.ends_at, true, timezone)}
          </p>
          {selectedShift.location_label && <p>{selectedShift.location_label}</p>}
          <p>
            {selectedShift.assigned_count} of {selectedShift.slots} places filled
          </p>
          <p>
            {selectedShift.assigned.map((person: Row) => person.display_name).join(', ') ||
              'No one assigned yet'}
          </p>
          {selectedShift.can_manage && selectedShift.assigned_count < selectedShift.slots && (
            <button
              type="button"
              class="button primary"
              onClick={() => {
                setAssign(selectedShift);
                setSelectedShift(null);
              }}
            >
              Assign staff
            </button>
          )}
          {!selectedShift.claimed_by_me &&
            selectedShift.assigned_count < selectedShift.slots &&
            me.user.volunteer_eligible && (
              <Action
                action={async () => {
                  await api('/schedules/' + selectedShift.id + '/claim', 'POST', {});
                  setSelectedShift(null);
                  refresh();
                }}
              >
                Claim opening
              </Action>
            )}
        </Modal>
      )}
      {error ? (
        <ErrorBox message={error} />
      ) : loading ? (
        <Loading />
      ) : !visibleShifts?.length ? (
        <Empty title="No shifts scheduled yet">Choose an event and add the first shift.</Empty>
      ) : null}
      {assign && (
        <Modal title="Assign staff" onClose={() => setAssign(null)}>
          <Form
            fields={[
              {
                name: 'user_id',
                label: 'Staff member',
                type: 'select',
                required: true,
                options: people?.map((p: Row) => ({ value: p.id, label: p.display_name })),
              },
            ]}
            submit="Assign"
            onSubmit={async (b) => {
              await api('/schedules/' + assign.id + '/assignments', 'POST', b);
              setAssign(null);
              refresh();
            }}
          />
        </Modal>
      )}
      {add && (
        <ShiftEditor
          copyShift={copyShift}
          eventId={eventId}
          departmentId={departmentId}
          org={org}
          departments={departments}
          selectedStart={selectedStart}
          localInput={localInput}
          onClose={() => setAdd(false)}
          onSaved={(shift) => {
            setLastShift(shift);
            setAdd(false);
          }}
        />
      )}
    </>
  );
}
