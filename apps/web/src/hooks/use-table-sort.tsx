import { useState } from 'preact/hooks';

type SortValue = string | number | boolean | null | undefined;

/** Sort only the rows supplied by the caller; pagination stays under server control. */
export function useTableSort<T>(
  rows: readonly T[] | undefined,
  value: (row: T, key: string) => SortValue,
) {
  const [sort, setSort] = useState<{ key: string; direction: 'ascending' | 'descending' } | null>(
    null,
  );
  const sorted = rows ? [...rows] : [];
  if (sort) {
    sorted.sort((left, right) => {
      const a = value(left, sort.key);
      const b = value(right, sort.key);
      if (a == null || b == null) return a == null ? (b == null ? 0 : 1) : -1;
      const order =
        typeof a === 'number' && typeof b === 'number'
          ? a - b
          : String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' });
      return sort.direction === 'ascending' ? order : -order;
    });
  }
  function header(key: string, label: string) {
    const active = sort?.key === key;
    return (
      <th scope="col" aria-sort={active ? sort.direction : 'none'}>
        <button
          type="button"
          class="table-sort"
          onClick={() =>
            setSort({
              key,
              direction: active && sort.direction === 'ascending' ? 'descending' : 'ascending',
            })
          }
        >
          {label}{' '}
          <span aria-hidden="true">
            {active ? (sort.direction === 'ascending' ? '↑' : '↓') : '↕'}
          </span>
        </button>
      </th>
    );
  }
  return { rows: sorted, header };
}
