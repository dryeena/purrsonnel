export function Pagination({
  page,
  pageSize,
  itemCount,
  onPage,
}: {
  page: number;
  pageSize: number;
  itemCount: number | undefined;
  onPage: (page: number) => void;
}) {
  return (
    <div class="pagination">
      <span>Page {page}</span>
      <div>
        <button
          type="button"
          class="button secondary small-button"
          disabled={page <= 1}
          onClick={() => onPage(page - 1)}
        >
          Previous
        </button>
        <button
          type="button"
          class="button secondary small-button"
          disabled={itemCount === undefined || itemCount < pageSize}
          onClick={() => onPage(page + 1)}
        >
          Next
        </button>
      </div>
    </div>
  );
}
