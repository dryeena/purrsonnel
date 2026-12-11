import { Action, Modal } from '../../components/ui';

export interface SignedDocument {
  id: string;
  title: string;
  version_number: number;
  body_markdown: string;
  display_name: string;
  legal_name: string | null;
  typed_name: string;
  signed_at: string;
  signature_svg: string | null;
  document_sha256: string;
  fields: { key: string; label: string }[];
  answers: Record<string, unknown>;
}

export function signatureImage(svg: string) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export function SignedDocumentDialog({
  document,
  onClose,
}: {
  document: SignedDocument;
  onClose: () => void;
}) {
  return (
    <Modal title={`Signed policy · ${document.title}`} onClose={onClose} wide>
      <p>
        Version {document.version_number} · Signed {new Date(document.signed_at).toLocaleString()}
      </p>
      <div class="document-body">{document.body_markdown}</div>
      {document.fields?.map((field) => (
        <div key={field.key}>
          <strong>{field.label}</strong>
          <p>{String(document.answers?.[field.key] ?? 'Not provided')}</p>
        </div>
      ))}
      <p>
        <strong>Name provided at signing:</strong> {document.typed_name}
      </p>
      {document.legal_name && (
        <p>
          <strong>Current legal name:</strong> {document.legal_name}
        </p>
      )}
      {document.signature_svg ? (
        <img
          src={signatureImage(document.signature_svg)}
          alt={`Signature of ${document.typed_name}`}
          style={{ maxWidth: '100%', width: '300px' }}
        />
      ) : (
        <p>No drawn signature was recorded for this older acknowledgment.</p>
      )}
      <p class="hash-line">Document SHA-256: {document.document_sha256}</p>
      <Action
        action={async () => {
          const { downloadSignedDocuments } = await import('./signed-pdf');
          await downloadSignedDocuments([document]);
        }}
      >
        Download PDF
      </Action>
    </Modal>
  );
}
