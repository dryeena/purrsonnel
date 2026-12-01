import { fireEvent, render, screen, within } from '@testing-library/preact';
import { expect, it } from 'vitest';

import { useTableSort } from '../src/hooks/use-table-sort';

function Example() {
  const table = useTableSort(
    [
      { id: 'one', name: 'Zebra', hours: 12 },
      { id: 'two', name: 'Alpaca', hours: 2 },
      { id: 'three', name: 'Cat', hours: null },
    ],
    (row, key) => (key === 'name' ? row.name : row.hours),
  );
  return (
    <table>
      <thead>
        <tr>
          {table.header('name', 'Name')}
          {table.header('hours', 'Hours')}
        </tr>
      </thead>
      <tbody>
        {table.rows.map((row) => (
          <tr key={row.id}>
            <td>{row.name}</td>
            <td>{row.hours}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

it('sorts rows in both directions with numeric values and accessible state', () => {
  render(<Example />);
  const names = () =>
    within(screen.getAllByRole('rowgroup')[1])
      .getAllByRole('row')
      .map((row) => within(row).getAllByRole('cell')[0].textContent);
  fireEvent.click(screen.getByRole('button', { name: 'Hours' }));
  expect(names()).toEqual(['Alpaca', 'Zebra', 'Cat']);
  expect(screen.getByRole('columnheader', { name: 'Hours' })).toHaveAttribute(
    'aria-sort',
    'ascending',
  );
  fireEvent.click(screen.getByRole('button', { name: 'Hours' }));
  expect(names()).toEqual(['Zebra', 'Alpaca', 'Cat']);
  fireEvent.click(screen.getByRole('button', { name: 'Name' }));
  expect(names()).toEqual(['Alpaca', 'Cat', 'Zebra']);
});
