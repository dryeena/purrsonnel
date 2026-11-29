import { useState } from 'preact/hooks';

import { Form, Panel } from '../../components/ui';
import { refresh } from '../../lib/events';
import { api } from '../../services/api-client';

export function LevelManager() {
  const [add, setAdd] = useState(false);
  return (
    <Panel
      title="Add personnel level"
      description="Each personnel level has a rank used to determine permissions."
    >
      <div class="setting-content">
        <button type="button" class="text-link" onClick={() => setAdd(!add)}>
          + Add personnel level
        </button>
        {add && (
          <Form
            fields={[
              { name: 'label', label: 'Level label', required: true },
              { name: 'slug', label: 'Stable slug', required: true },
              {
                name: 'rank',
                label: 'Ordinal rank',
                type: 'number',
                min: 1,
                max: 1000,
                required: true,
              },
            ]}
            submit="Create level"
            onSubmit={async (b) => {
              await api('/levels', 'POST', b);
              setAdd(false);
              refresh();
            }}
          />
        )}
      </div>
    </Panel>
  );
}
