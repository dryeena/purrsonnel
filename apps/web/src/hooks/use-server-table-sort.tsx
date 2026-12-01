import { useState } from 'preact/hooks';

/** Server-side sorting is applied before pagination, across the whole result set. */
export function useServerTableSort(
  initial: string,
  initialOrder: 'asc' | 'desc',
  resetPage: () => void,
) {
  const [sort, setSort] = useState(initial);
  const [order, setOrder] = useState<'asc' | 'desc'>(initialOrder);
  function header(key: string, label: string) {
    const active = sort === key;
    return (
      <th scope="col" aria-sort={active ? (order === 'asc' ? 'ascending' : 'descending') : 'none'}>
        <button
          type="button"
          class="table-sort"
          onClick={() => {
            setOrder(active && order === 'asc' ? 'desc' : 'asc');
            setSort(key);
            resetPage();
          }}
        >
          {label} <span aria-hidden="true">{active ? (order === 'asc' ? '↑' : '↓') : '↕'}</span>
        </button>
      </th>
    );
  }
  return { sort, order, header };
}
