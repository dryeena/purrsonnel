import { readFileSync } from 'node:fs';
import { afterEach, expect, it, vi } from 'vitest';

import { createSignedPdf } from '../src/features/terms/signed-pdf';

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('creates a real multipage PDF with a recorded signature image and embedded font', async () => {
  const font = readFileSync('public/fonts/NotoSans-Regular.ttf');
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(font)));
  class TestImage {
    onload: (() => void) | null = null;
    onerror: (() => void) | null = null;
    set src(_value: string) {
      queueMicrotask(() => this.onload?.());
    }
  }
  vi.stubGlobal('Image', TestImage);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    fillStyle: '',
    fillRect: vi.fn(),
    drawImage: vi.fn(),
  } as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue(
    `data:image/png;base64,${readFileSync('public/branding/icon-192.png').toString('base64')}`,
  );
  const record = {
    id: 'one',
    title: 'Safety',
    version_number: 1,
    body_markdown: 'Exact policy text',
    display_name: 'Person',
    legal_name: 'Alex Smith',
    typed_name: 'Alex Smith',
    signed_at: '2026-12-10T12:00:00Z',
    signature_svg: '<svg><path d="M 1 1 L 2 2"/></svg>',
    document_sha256: 'abc',
    fields: [],
    answers: {},
  };
  const pdf = await createSignedPdf([record, { ...record, id: 'two' }]);
  expect(pdf.getNumberOfPages()).toBe(2);
  const bytes = new Uint8Array(pdf.output('arraybuffer'));
  expect(new TextDecoder().decode(bytes.slice(0, 5))).toBe('%PDF-');
  expect(new TextDecoder().decode(bytes)).toContain('/Subtype /Image');
});
