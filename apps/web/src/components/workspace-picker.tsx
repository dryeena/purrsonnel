export interface WorkspaceOption {
  id: string;
  name: string;
  role: 'member' | 'hr' | 'system';
}

interface Props {
  value: string;
  workspaces: WorkspaceOption[];
  disabled?: boolean;
  onChange: (id: string) => void;
}

export function WorkspacePicker({ value, workspaces, disabled, onChange }: Props) {
  const selected = workspaces.find((workspace) => workspace.id === value);
  return (
    <label class="workspace">
      <span class="workspace-mark" aria-hidden="true">
        {selected?.name.charAt(0) || 'W'}
      </span>
      <span class="workspace-choice">
        <small>Workspace</small>
        <strong aria-hidden="true">{selected?.name || 'Loading workspaces…'}</strong>
      </span>
      <span class="workspace-chevron" aria-hidden="true">
        ⌄
      </span>
      <select
        aria-label="Workspace"
        value={value}
        disabled={disabled || workspaces.length === 0}
        onChange={(event) => {
          const next = event.currentTarget.value;
          // Keep the displayed selection until the server confirms access.
          event.currentTarget.value = value;
          onChange(next);
        }}
      >
        {!selected && <option value={value}>Loading workspaces…</option>}
        {workspaces.map((workspace) => (
          <option key={workspace.id} value={workspace.id}>
            {workspace.name}
          </option>
        ))}
      </select>
    </label>
  );
}
