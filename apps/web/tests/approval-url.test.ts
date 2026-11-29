import { describe, expect, it } from 'vitest';

import { parseApprovalInput } from '../src/features/volunteers/approval-url';

describe('volunteer approval links', () => {
  const origin = 'https://purrsonnel.example';
  it('retains the workspace on a same-site QR link', () => {
    expect(
      parseApprovalInput(
        `${origin}/volunteer/approve?t=secret&workspace=22222222-2222-4222-8222-222222222222`,
        origin,
      ),
    ).toEqual({
      token: 'secret',
      workspace: '22222222-2222-4222-8222-222222222222',
    });
  });
  it('treats older links as belonging to the original workspace', () => {
    expect(parseApprovalInput(`${origin}/volunteer/approve?t=secret`, origin).workspace).toBe(
      '00000000-0000-4000-8000-000000000001',
    );
    expect(parseApprovalInput('secret', origin)).toEqual({ token: 'secret', workspace: null });
  });
  it.each([
    'https://evil.example/volunteer/approve?t=secret',
    `${origin}/wrong?t=secret`,
    `${origin}/volunteer/approve?t=secret&workspace=bad`,
    `${origin}/volunteer/approve?t=secret&t=other`,
  ])('rejects an invalid approval link', (value) => {
    expect(() => parseApprovalInput(value, origin)).toThrow();
  });
});
