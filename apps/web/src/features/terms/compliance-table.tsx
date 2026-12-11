import { useEffect, useState } from 'preact/hooks';

import { Action, Badge, ErrorBox, Loading, Pagination, Panel } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { useServerTableSort } from '../../hooks/use-server-table-sort';
import { date } from '../../lib/date';
import { api } from '../../services/api-client';
import type { Row } from '../../types/api';

import type { SignedDocument } from './signed-document';
import { SignedDocumentDialog } from './signed-document';

export function ComplianceTable() {
  const [compliancePage, setCompliancePage] = useState(1);
  const [selected, setSelected] = useState<string[]>([]);
  const [history, setHistory] = useState(false);
  const [document, setDocument] = useState<SignedDocument | null>(null);
  const { data: access } = useData<{ can_view_others: boolean }>('/terms/signatures/access');
  const sortedCompliance = useServerTableSort('display_name', 'asc', () => setCompliancePage(1));
  const {
    data: compliance,
    error,
    loading,
  } = useData<Row[]>(
    `/terms/compliance?page=${compliancePage}&page_size=25&sort=${sortedCompliance.sort}&order=${sortedCompliance.order}${history ? '&history=true' : ''}`,
  );
  useEffect(() => {
    const reset = () => {
      setSelected([]);
      setDocument(null);
      setHistory(false);
      setCompliancePage(1);
    };
    window.addEventListener('purrsonnel:workspace-changed', reset);
    return () => window.removeEventListener('purrsonnel:workspace-changed', reset);
  }, []);
  const signed =
    compliance?.filter((row) => row.signature_id).map((row) => row.signature_id as string) || [];
  async function loadEvidence(ids: string[]) {
    return api<SignedDocument[]>('/terms/signatures/batch', 'POST', { signature_ids: ids });
  }
  return (
    <Panel
      title="Current version acknowledgments"
      description="Each applicable policy is tracked separately."
    >
      {error && <ErrorBox message={error} />}
      {loading && <Loading />}
      {access?.can_view_others && (
        <div class="row-actions">
          <button
            type="button"
            class="button secondary small-button"
            onClick={() => {
              setHistory(!history);
              setCompliancePage(1);
            }}
          >
            {history ? 'Current compliance' : 'Show signed history'}
          </button>
          <button
            type="button"
            class="button secondary small-button"
            disabled={!signed.length || new Set([...selected, ...signed]).size > 100}
            onClick={() => setSelected((current) => Array.from(new Set([...current, ...signed])))}
          >
            Select signed on this page
          </button>
          <span>{selected.length} selected (maximum 100)</span>
          <Action
            disabled={!selected.length}
            action={async () => {
              const records = await loadEvidence(selected);
              const { downloadSignedDocuments } = await import('./signed-pdf');
              await downloadSignedDocuments(records);
            }}
          >
            Download selected as PDF
          </Action>
          {selected.length > 0 && (
            <button type="button" class="text-link" onClick={() => setSelected([])}>
              Clear selection
            </button>
          )}
        </div>
      )}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              {access?.can_view_others && <th scope="col">SELECT</th>}
              {sortedCompliance.header('display_name', 'PERSON')}
              {sortedCompliance.header('title', 'POLICY')}
              {sortedCompliance.header('version_number', 'VERSION')}
              {sortedCompliance.header('signed_at', 'ACKNOWLEDGMENT')}
              {access?.can_view_others && <th scope="col">SIGNED DOCUMENT</th>}
            </tr>
          </thead>
          <tbody>
            {compliance?.map((r) => (
              <tr key={`${r.user_id}:${r.term_id}:${r.version_number}`}>
                {access?.can_view_others && (
                  <td>
                    {r.signature_id && (
                      <input
                        type="checkbox"
                        aria-label={`Select ${r.display_name}, ${r.title}`}
                        checked={selected.includes(r.signature_id)}
                        disabled={!selected.includes(r.signature_id) && selected.length >= 100}
                        onChange={(event) => {
                          const checked = event.currentTarget.checked;
                          setSelected((current) =>
                            checked
                              ? [...current, r.signature_id]
                              : current.filter((id) => id !== r.signature_id),
                          );
                        }}
                      />
                    )}
                  </td>
                )}
                <td>{r.display_name}</td>
                <td>{r.title}</td>
                <td>v{r.version_number}</td>
                <td>
                  <Badge tone={r.signed_at ? 'green' : 'amber'}>
                    {r.signed_at ? date(r.signed_at) : 'Pending'}
                  </Badge>
                </td>
                {access?.can_view_others && (
                  <td>
                    {r.signature_id && (
                      <Action
                        className="text-link"
                        action={async () => {
                          const records = await loadEvidence([r.signature_id]);
                          setDocument(records[0]);
                        }}
                      >
                        View signed
                      </Action>
                    )}
                  </td>
                )}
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
      {document && <SignedDocumentDialog document={document} onClose={() => setDocument(null)} />}
    </Panel>
  );
}
