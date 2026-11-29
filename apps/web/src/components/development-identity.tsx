import type { Identity } from '../types/api';

export function DevelopmentIdentity({
  identity,
  switching,
  onSwitch,
}: {
  identity: Identity;
  switching: boolean;
  onSwitch: (id: string) => void;
}) {
  if (!identity.dev_mode) return null;
  return (
    <div class="dev-strip">
      <span>
        <b>DEV MODE</b> Fictional data · development authentication
      </span>
      <label>
        Viewing as{' '}
        <select
          aria-label="Development identity"
          value={identity.user.id}
          disabled={switching}
          onChange={(event) => onSwitch(event.currentTarget.value)}
        >
          {identity.identities.map((person) => (
            <option key={person.id} value={person.id}>
              {person.display_name} · {person.email.split('@')[0].replace('dev.', '')}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}
