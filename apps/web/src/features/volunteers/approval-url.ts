const ORIGINAL_WORKSPACE = '00000000-0000-4000-8000-000000000001';
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

/** Extract only the approval token and workspace from a same-site QR link. */
export function parseApprovalInput(value: string, origin: string) {
  const input = value.trim();
  if (!input) throw new Error('Paste an approval link or token.');
  if (!input.includes('://')) return { token: input, workspace: null };
  const url = new URL(input);
  if (url.origin !== origin || url.pathname !== '/volunteer/approve')
    throw new Error('Use a Purrsonnel approval link from this site.');
  const token = url.searchParams.get('t');
  const workspace = url.searchParams.get('workspace') || ORIGINAL_WORKSPACE;
  if (!token || url.searchParams.getAll('t').length !== 1)
    throw new Error('The approval link has no valid token.');
  if (!UUID.test(workspace) || url.searchParams.getAll('workspace').length > 1)
    throw new Error('The approval link has an invalid workspace.');
  return { token, workspace };
}
