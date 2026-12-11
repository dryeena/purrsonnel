import { fireEvent, render, screen, waitFor } from '@testing-library/preact';
import { afterEach, expect, it, vi } from 'vitest';

import { ComplianceTable } from '../src/features/terms/compliance-table';

const download = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));
vi.mock('../src/features/terms/signed-pdf', () => ({ downloadSignedDocuments: download }));
afterEach(() => {
  vi.unstubAllGlobals();
  download.mockClear();
});

const signed = {
  id: 'signature',
  title: 'Safety policy',
  version_number: 1,
  body_markdown: 'The exact policy text.',
  display_name: 'Alex',
  legal_name: 'Alex Smith',
  typed_name: 'Alex Smith',
  signed_at: '2026-12-10T12:00:00Z',
  signature_svg: '<svg><path d="M 1 1 L 2 2"/></svg>',
  document_sha256: 'abc',
  fields: [],
  answers: {},
};
function mockApi(allowed: boolean) {
  const fetcher = vi.fn().mockImplementation((url: string) => {
    if (url.includes('/terms/signatures/access'))
      return Promise.resolve(new Response(JSON.stringify({ can_view_others: allowed })));
    if (url.includes('/terms/signatures/batch'))
      return Promise.resolve(new Response(JSON.stringify([signed])));
    return Promise.resolve(
      new Response(
        JSON.stringify([
          {
            user_id: 'person',
            term_id: 'term',
            display_name: 'Alex',
            title: 'Safety policy',
            version_number: 1,
            signed_at: signed.signed_at,
            signature_id: 'signature',
          },
        ]),
      ),
    );
  });
  vi.stubGlobal('fetch', fetcher);
  return fetcher;
}
it('lets HR inspect and download the exact signed policy', async () => {
  const fetcher = mockApi(true);
  render(<ComplianceTable />);
  fireEvent.click(await screen.findByRole('button', { name: 'View signed' }));
  expect(await screen.findByText('The exact policy text.')).toBeVisible();
  expect(screen.getByText('Current legal name:').parentElement).toHaveTextContent('Alex Smith');
  expect(screen.getByRole('img', { name: 'Signature of Alex Smith' })).toBeVisible();
  fireEvent.click(screen.getByRole('button', { name: 'Download PDF' }));
  await waitFor(() => expect(download).toHaveBeenCalledWith([signed]));
  expect(fetcher).toHaveBeenCalledWith(
    '/api/v1/terms/signatures/batch',
    expect.objectContaining({ method: 'POST', body: '{"signature_ids":["signature"]}' }),
  );
});
it('lets HR download selected signed policies together', async () => {
  mockApi(true);
  render(<ComplianceTable />);
  fireEvent.click(await screen.findByRole('checkbox', { name: 'Select Alex, Safety policy' }));
  fireEvent.click(screen.getByRole('button', { name: 'Download selected as PDF' }));
  await waitFor(() => expect(download).toHaveBeenCalledWith([signed]));
});
it('shows leads signed status without evidence controls', async () => {
  const fetcher = mockApi(false);
  render(<ComplianceTable />);
  expect(await screen.findByText('Safety policy')).toBeVisible();
  expect(screen.queryByRole('button', { name: 'View signed' })).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: 'Download selected as PDF' }),
  ).not.toBeInTheDocument();
  expect(fetcher.mock.calls.some(([url]) => String(url).includes('/terms/signatures/batch'))).toBe(
    false,
  );
});
