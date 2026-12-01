import { useState } from 'preact/hooks';

import { Badge, Pagination, Panel } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useServerTableSort } from '../../hooks/use-server-table-sort';
import { date } from '../../lib/date';
import type { Row } from '../../types/api';

export function ComplianceTable() {
  const [compliancePage, setCompliancePage] = useState(1);
  const sortedCompliance = useServerTableSort('display_name', 'asc', () => setCompliancePage(1));
  const { data: compliance } = useData<Row[]>(
    `/terms/compliance?page=${compliancePage}&page_size=25&sort=${sortedCompliance.sort}&order=${sortedCompliance.order}`,
  );
  return (
    <Panel
      title="Current version acknowledgments"
      description="Each applicable policy is tracked separately."
    >
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              {sortedCompliance.header('display_name', 'PERSON')}
              {sortedCompliance.header('title', 'POLICY')}
              {sortedCompliance.header('version_number', 'VERSION')}
              {sortedCompliance.header('signed_at', 'ACKNOWLEDGMENT')}
            </tr>
          </thead>
          <tbody>
            {compliance?.map((r) => (
              <tr key={`${r.user_id}:${r.term_id}`}>
                <td>{r.display_name}</td>
                <td>{r.title}</td>
                <td>v{r.version_number}</td>
                <td>
                  <Badge tone={r.signed_at ? 'green' : 'amber'}>
                    {r.signed_at ? date(r.signed_at) : 'Pending'}
                  </Badge>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Pagination
        page={compliancePage}
        pageSize={25}
        itemCount={compliance?.length}
        onPage={setCompliancePage}
      />
    </Panel>
  );
}
