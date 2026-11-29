import { useEffect, useState } from 'preact/hooks';

import { ErrorBox, Loading, Panel } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api, apiForWorkspace } from '../../services/api-client';

interface EventOption {
  id: string;
  name: string;
  year: number;
  starts_at: string | null;
  active: boolean;
}
interface Department {
  id: string;
  name: string;
}
interface Shift {
  department_id: string;
  department: string;
}
export function ScheduleCopy({
  source,
  target,
  sourceEvents,
  targetEvents,
  departments,
}: {
  source: string;
  target: string;
  sourceEvents: EventOption[];
  targetEvents: EventOption[];
  departments: Department[];
}) {
  const [sourceEvent, setSourceEvent] = useState('');
  const [targetEvent, setTargetEvent] = useState('');
  const [shifts, setShifts] = useState<Shift[]>([]);
  const [mapping, setMapping] = useState<Record<string, string>>({});
  const [align, setAlign] = useState(false);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  useEffect(() => {
    let alive = true;
    setShifts([]);
    setMapping({});
    setError('');
    if (!sourceEvent) {
      setLoading(false);
      return () => {
        alive = false;
      };
    }
    setLoading(true);
    void apiForWorkspace<Shift[]>(source, `/schedules?event_id=${encodeURIComponent(sourceEvent)}`)
      .then((items) => {
        if (alive) setShifts(items);
      })
      .catch((e: Error) => {
        if (alive) setError(e.message);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [source, sourceEvent]);
  const sourceDepartments = [
    ...new Map(shifts.map((shift) => [shift.department_id, shift.department])).entries(),
  ];
  const sourceStart = sourceEvents.find((event) => event.id === sourceEvent)?.starts_at;
  const targetStart = targetEvents.find((event) => event.id === targetEvent)?.starts_at;
  const canAlign =
    !!sourceStart &&
    !!targetStart &&
    Number.isFinite(Date.parse(sourceStart)) &&
    Number.isFinite(Date.parse(targetStart));
  async function copy() {
    setBusy(true);
    setMessage('');
    setError('');
    try {
      const offset =
        align && canAlign && sourceStart && targetStart
          ? Math.round((Date.parse(targetStart) - Date.parse(sourceStart)) / 1000)
          : 0;
      if (offset < -2147483648 || offset > 2147483647)
        throw new Error('The events are too far apart to align their schedules.');
      const result = await api<{
        shifts: number;
        assignments: number;
        skipped_assignments: number;
      }>(`/workspaces/${target}/schedules/copy`, 'POST', {
        source_workspace_id: source,
        source_event_id: sourceEvent,
        target_event_id: targetEvent,
        department_map: mapping,
        offset_seconds: offset,
      });
      setMessage(
        `Copied ${result.shifts} shifts and ${result.assignments} assignments. ${result.skipped_assignments} assignments could not transfer because the person is not an active eligible member here.`,
      );
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Panel
      title="Copy a schedule"
      description="Choose an event and match its departments to teams in this workspace."
    >
      <label class="field">
        Source event
        <select value={sourceEvent} onChange={(e) => setSourceEvent(e.currentTarget.value)}>
          <option value="">Choose an event</option>
          {sourceEvents.map((event) => (
            <option key={event.id} value={event.id}>
              {event.name} ({event.year}){event.active ? '' : ' · Completed'}
            </option>
          ))}
        </select>
      </label>
      <label class="field">
        Destination event
        <select value={targetEvent} onChange={(e) => setTargetEvent(e.currentTarget.value)}>
          <option value="">Choose an event</option>
          {targetEvents.map((event) => (
            <option key={event.id} value={event.id}>
              {event.name} ({event.year}){event.active ? '' : ' · Completed'}
            </option>
          ))}
        </select>
      </label>
      {loading && <Loading />}
      {sourceEvent && !loading && shifts.length === 0 && !error && (
        <p>No shifts were found for this event.</p>
      )}
      {sourceDepartments.map(([id, name]) => (
        <label class="field" key={id}>
          Destination for {name}
          <select
            value={mapping[id] || ''}
            onChange={(e) => {
              const value = e.currentTarget.value;
              setMapping((current) => ({ ...current, [id]: value }));
            }}
          >
            <option value="">Choose a department</option>
            {departments.map((department) => (
              <option key={department.id} value={department.id}>
                {department.name}
              </option>
            ))}
          </select>
        </label>
      ))}
      <label>
        <input
          type="checkbox"
          checked={align && canAlign}
          disabled={!canAlign}
          onChange={(e) => setAlign(e.currentTarget.checked)}
        />{' '}
        Align shift times with the destination event start
      </label>
      {error && <ErrorBox message={error} />}
      {message && <p role="status">{message}</p>}
      <div>
        <button
          type="button"
          class="button secondary"
          disabled={
            busy ||
            loading ||
            !sourceEvent ||
            !targetEvent ||
            !shifts.length ||
            sourceDepartments.some(([id]) => !mapping[id])
          }
          onClick={() => void copy()}
        >
          Copy schedule
        </button>
      </div>
    </Panel>
  );
}
