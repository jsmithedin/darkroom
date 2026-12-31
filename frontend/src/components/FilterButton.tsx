/** Shows and hides a page's filter panel, and says how many filters are on while it is closed. */
export function FilterButton({
  open,
  count,
  controls,
  onToggle,
}: {
  open: boolean;
  count: number;
  /** The id of the panel. */
  controls: string;
  onToggle: () => void;
}) {
  return (
    <button type="button" className="button" aria-expanded={open} aria-controls={controls} onClick={onToggle}>
      Filter{count > 0 && <span className="badge low">{count}</span>}
    </button>
  );
}
