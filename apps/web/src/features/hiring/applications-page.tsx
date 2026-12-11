import { useState } from 'preact/hooks';

import { Avatar, Empty, ErrorBox, Loading, PageHead, Panel, Status } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useServerTableSort } from '../../hooks/use-server-table-sort';
import { useAuth } from '../../lib/auth';
import { date } from '../../lib/date';
import { can } from '../../lib/permissions';
import type { Row } from '../../types/api';

import { ApplicationDetails } from './application-details';
import { Finalize } from './finalize-dialog';
import { HiringApprovalSettings } from './hiring-approval-settings';
import { ScheduleInterview } from './schedule-interview';

export function Applications(_: { path?: string }) {
  const me = useAuth();
  const [detail, setDetail] = useState<string | null>(null);
  const [final, setFinal] = useState<Row | null>(null);
  const [schedule, setSchedule] = useState<Row | null>(null);
  const [status, setStatus] = useState('');
  const [page, setPage] = useState(1);
  const sorted = useServerTableSort('created_at', 'desc', () => setPage(1));
  const inProgress = new URLSearchParams(location.search).get('in_progress') === '1';
  const {
    data: rows,
    error,
    loading,
  } = useData<Row[]>(
    `/applications?page=${page}&page_size=25&sort=${sorted.sort}&order=${sorted.order}${status ? `&status=${encodeURIComponent(status)}` : ''}${inProgress ? '&in_progress=true' : ''}`,
  );
  return (
    <>
      <PageHead
        eyebrow="THE NEXT GREAT TEAMMATE"
        title="Applications"
        description={
          can(me, 'applications.review')
            ? 'A thoughtful process for every person who raises their hand.'
            : 'Your next opportunity, one step at a time.'
        }
      >
        <HiringApprovalSettings />
      </PageHead>
      <Panel>
        <div class="directory-toolbar">
          <select
            value={status}
            aria-label="Filter applications by status"
            onChange={(e) => {
              setStatus(e.currentTarget.value);
              setPage(1);
            }}
          >
            <option value="">All statuses</option>
            {[
              'draft',
              'submitted',
              'screening',
              'interviewing',
              'offered',
              'approved',
              'rejected',
            ].map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
          <span class="result-count">{rows?.length || 0} applications on this page</span>
          {inProgress && <span class="result-count">In progress</span>}
        </div>
        {error ? (
          <ErrorBox message={error} />
        ) : loading ? (
          <Loading />
        ) : rows?.length ? (
          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  {sorted.header('applicant_name', 'APPLICANT')}
                  {sorted.header('position', 'POSITION')}
                  {sorted.header('department', 'DEPARTMENT')}
                  {sorted.header('status', 'STATUS')}
                  {sorted.header('submitted_at', 'SUBMITTED')}
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map((a) => (
                  <tr key={a.id}>
                    <td>
                      <div class="person-cell">
                        <Avatar small name={a.applicant_name} />
                        <span>
                          <strong>{a.applicant_name}</strong>
                          <small>
                            {[
                              a.applicant_level || 'No personnel level',
                              a.applicant_role,
                              a.applicant_department,
                            ]
                              .filter(Boolean)
                              .join(' · ')}
                          </small>
                        </span>
                      </div>
                    </td>
                    <td>{a.position}</td>
                    <td>{a.department}</td>
                    <td>
                      <Status value={a.status} />
                    </td>
                    <td>{date(a.submitted_at)}</td>
                    <td>
                      <div class="row-actions">
                        <button type="button" class="text-link" onClick={() => setDetail(a.id)}>
                          View answers
                        </button>
                        {can(me, 'interviews.manage') &&
                          ['submitted', 'screening', 'interviewing'].includes(a.status) && (
                            <button
                              type="button"
                              class="button secondary small-button"
                              onClick={() => setSchedule(a)}
                            >
                              Schedule interview
                            </button>
                          )}
                        {((a.hiring_owner_user_id === me.user.id &&
                          can(me, 'interviews.finalize')) ||
                          can(me, 'workspace.roles.manage')) &&
                          ['submitted', 'screening', 'interviewing', 'offered'].includes(
                            a.status,
                          ) && (
                            <button
                              type="button"
                              class="button secondary small-button"
                              onClick={() => setFinal(a)}
                            >
                              Final decision
                            </button>
                          )}
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <Empty title="No applications in this view">
            Find an open position to start your next chapter.
          </Empty>
        )}
        <div class="pagination">
          <span>Page {page}</span>
          <div>
            <button
              type="button"
              class="button secondary small-button"
              disabled={page === 1}
              onClick={() => setPage((value) => value - 1)}
            >
              Previous
            </button>
            <button
              type="button"
              class="button secondary small-button"
              disabled={!rows || rows.length < 25}
              onClick={() => setPage((value) => value + 1)}
            >
              Next
            </button>
          </div>
        </div>
      </Panel>
      {detail && <ApplicationDetails id={detail} onClose={() => setDetail(null)} />}{' '}
      {final && <Finalize application={final} onClose={() => setFinal(null)} />}
      {schedule && <ScheduleInterview application={schedule} onClose={() => setSchedule(null)} />}
    </>
  );
}
