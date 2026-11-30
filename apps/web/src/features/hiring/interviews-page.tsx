import { useState } from 'preact/hooks';

import {
  Avatar,
  Empty,
  ErrorBox,
  Form,
  Icon,
  Loading,
  Modal,
  PageHead,
  Panel,
  Status,
} from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useAuth } from '../../lib/auth';
import { date } from '../../lib/date';
import { refresh } from '../../lib/events';
import { can } from '../../lib/permissions';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';
import { InterviewEditor } from '../lifecycle';

import { Finalize } from './finalize-dialog';
import { Notes } from './notes-dialog';
import { ScheduleInterview } from './schedule-interview';

export function Interviews(_: { path?: string }) {
  const me = useAuth();
  const { data, error, loading } = useData<Row[]>('/interviews?page_size=100');
  const [schedule, setSchedule] = useState(false);
  const [recommend, setRecommend] = useState<Row | null>(null);
  const [final, setFinal] = useState<Row | null>(null);
  const [notes, setNotes] = useState<Row | null>(null);
  return (
    <>
      <PageHead
        eyebrow="MAKE ROOM FOR A CONVERSATION"
        title="Interviews"
        description="Meet the person behind the application. Give everyone a fair hearing."
      >
        {can(me, 'interviews.manage') && (
          <button type="button" class="button primary" onClick={() => setSchedule(true)}>
            <Icon name="plus" size={16} />
            Schedule interview
          </button>
        )}
      </PageHead>
      {error ? (
        <ErrorBox message={error} />
      ) : loading ? (
        <Loading />
      ) : data?.length ? (
        <div class="interview-grid">
          {data.map((i) => (
            <Panel key={i.id}>
              <div class="interview-card">
                <div class="policy-top">
                  <div class="person-cell">
                    <Avatar name={i.applicant_name} />
                    <div>
                      <h2>{i.applicant_name}</h2>
                      <p>{i.position}</p>
                    </div>
                  </div>
                  <Status value={i.status} />
                </div>
                <div class="interview-details">
                  <p>
                    <Icon name="calendar" size={17} />
                    {date(i.scheduled_start_at, true, i.timezone)}
                  </p>
                  <p>
                    <Icon name="clock" size={17} />
                    {Math.round(
                      (new Date(i.scheduled_end_at).getTime() -
                        new Date(i.scheduled_start_at).getTime()) /
                        60000,
                    )}{' '}
                    minutes · {i.timezone}
                  </p>
                  <p>
                    <Icon name="organization" size={17} />
                    {i.location_label}
                  </p>
                  {i.location_url?.startsWith('https://') && (
                    <a class="text-link" href={i.location_url} target="_blank" rel="noreferrer">
                      Open meeting link ↗
                    </a>
                  )}
                </div>
                <div class="panel-responses">
                  <h3>Panel recommendations</h3>
                  {i.panel.map((p: Row) => (
                    <div key={p.user_id}>
                      <span>{p.display_name}</span>
                      <Status value={p.response} />
                    </div>
                  ))}
                </div>
                <p class="small-note">
                  Panel members record recommendations here. The hiring owner or HR makes the final
                  application decision.
                </p>
                <div class="row-actions">
                  <InterviewEditor interview={i} />
                  {i.panel.some((p: Row) => p.user_id === me.user.id) &&
                    i.application_status === 'interviewing' && (
                      <button type="button" class="button primary" onClick={() => setRecommend(i)}>
                        My recommendation
                      </button>
                    )}
                  {i.applicant_user_id !== me.user.id && (
                    <button type="button" class="button secondary" onClick={() => setNotes(i)}>
                      Notes
                    </button>
                  )}
                  {((i.hiring_owner_user_id === me.user.id && can(me, 'interviews.finalize')) ||
                    can(me, 'workspace.roles.manage')) &&
                    ['submitted', 'screening', 'interviewing', 'offered'].includes(
                      i.application_status,
                    ) && (
                      <button
                        type="button"
                        class="button primary small-button"
                        onClick={() =>
                          setFinal({
                            id: i.application_id,
                            position: i.position,
                            applicant_name: i.applicant_name,
                          })
                        }
                      >
                        Make final decision
                      </button>
                    )}
                </div>
              </div>
            </Panel>
          ))}
        </div>
      ) : (
        <Panel>
          <Empty title="No conversations scheduled yet">
            Upcoming interviews will have a home here.
          </Empty>
        </Panel>
      )}
      {schedule && <ScheduleInterview onClose={() => setSchedule(false)} />}
      {recommend && (
        <Modal
          title={`Recommendation · ${recommend.applicant_name}`}
          onClose={() => setRecommend(null)}
        >
          <Form
            fields={[
              {
                name: 'decision',
                label: 'Recommendation',
                type: 'select',
                required: true,
                options: [
                  { value: 'approve', label: 'Approve' },
                  { value: 'deny', label: 'Deny' },
                ],
              },
              {
                name: 'note',
                label: 'Feedback (required for denial)',
                type: 'textarea',
                maxLength: 2000,
              },
            ]}
            submit="Record recommendation"
            onSubmit={async (b) => {
              await api(`/interviews/${recommend.id}/my-decision`, 'PUT', b);
              setRecommend(null);
              refresh();
            }}
          />
        </Modal>
      )}
      {final && <Finalize application={final} onClose={() => setFinal(null)} />}{' '}
      {notes && <Notes interview={notes} onClose={() => setNotes(null)} />}
    </>
  );
}
