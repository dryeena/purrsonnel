import { ErrorBox, Form, Loading, Panel } from '../../components/ui';
import { useData } from '../../hooks/use-data';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';

interface PushAdminSettings {
  subject: string | null;
  key_configured: boolean;
  enabled: boolean;
}

/** The contact is public metadata; VAPID signing keys stay on the server. */
export function PushSettings() {
  const { data, loading, error } = useData<PushAdminSettings>('/push/admin-config');
  return (
    <Panel
      title="Phone notifications"
      description="Configure the contact used by the push service."
    >
      <div class="setting-content">
        {loading && <Loading />}
        {error && <ErrorBox message={error} />}
        {data && (
          <>
            <p>
              {data.enabled
                ? 'Push service is configured.'
                : data.key_configured
                  ? 'Add an operator contact to finish configuring push.'
                  : 'Signing keys must be configured on the server before notifications can be sent.'}
            </p>
            <p>People will need a trusted HTTPS gateway to enable alerts on their phones.</p>
            <Form
              fields={[
                {
                  name: 'subject',
                  label: 'Operator contact email or HTTPS URL',
                  required: true,
                  maxLength: 500,
                  value: data.subject?.replace(/^mailto:/, '') || '',
                },
              ]}
              submit="Save contact"
              onSubmit={async (body) => {
                const contact = String(body.subject).trim();
                await api('/push/admin-config', 'PUT', {
                  subject:
                    contact.startsWith('https://') || contact.startsWith('mailto:')
                      ? contact
                      : `mailto:${contact}`,
                });
                refresh();
              }}
            />
          </>
        )}
      </div>
    </Panel>
  );
}
