import { jsPDF } from 'jspdf';

import type { SignedDocument } from './signed-document';
import { signatureImage } from './signed-document';

async function signatureCanvas(svg: string): Promise<HTMLCanvasElement> {
  const image = new Image();
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error('Could not render the recorded signature.'));
    image.src = signatureImage(svg);
  });
  const canvas = document.createElement('canvas');
  canvas.width = 1200;
  canvas.height = 320;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('This browser could not render the signature.');
  context.fillStyle = '#ffffff';
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas;
}

/** A single PDF contains each selected person's exact signed policy version. */
export async function createSignedPdf(records: SignedDocument[]) {
  if (!records.length) throw new Error('Select at least one signed policy.');
  const fontResponse = await fetch('/fonts/NotoSans-Regular.ttf');
  if (!fontResponse.ok) throw new Error('The PDF font could not be loaded.');
  const bytes = new Uint8Array(await fontResponse.arrayBuffer());
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 8192)
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 8192));
  const pdf = new jsPDF({ unit: 'pt', format: 'letter', compress: true });
  pdf.addFileToVFS('NotoSans-Regular.ttf', btoa(binary));
  pdf.addFont('NotoSans-Regular.ttf', 'NotoSans', 'normal');
  pdf.setFont('NotoSans');
  const pageHeight = pdf.internal.pageSize.getHeight();
  const width = pdf.internal.pageSize.getWidth() - 96;
  let y = 48;
  function space(height: number) {
    if (y + height > pageHeight - 48) {
      pdf.addPage();
      y = 48;
    }
  }
  function write(text: string, size = 10) {
    pdf.setFontSize(size);
    const lines: string[] = pdf.splitTextToSize(text || ' ', width);
    for (const line of lines) {
      space(size * 1.5);
      pdf.text(line, 48, y);
      y += size * 1.5;
    }
    y += 5;
  }
  for (const [index, record] of records.entries()) {
    if (index) {
      pdf.addPage();
      y = 48;
    }
    write(record.title, 16);
    write(
      `Version ${record.version_number} · Signed ${new Date(record.signed_at).toLocaleString()}`,
    );
    write(record.body_markdown);
    for (const field of record.fields || [])
      write(`${field.label}: ${String(record.answers?.[field.key] ?? 'Not provided')}`);
    write(`Name provided at signing: ${record.typed_name}`);
    if (record.legal_name) write(`Current legal name: ${record.legal_name}`);
    if (record.signature_svg) {
      const canvas = await signatureCanvas(record.signature_svg);
      space(100);
      pdf.addImage(canvas, 'PNG', 48, y, 300, 80);
      y += 90;
    } else write('No drawn signature was recorded for this older acknowledgment.');
    write(`Document SHA-256: ${record.document_sha256}`, 8);
  }
  return pdf;
}

export async function downloadSignedDocuments(records: SignedDocument[]) {
  const pdf = await createSignedPdf(records);
  pdf.save(records.length === 1 ? 'signed-policy.pdf' : 'signed-policies.pdf');
}
