import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";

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
    <Button variant="secondary" aria-expanded={open} aria-controls={controls} onClick={onToggle}>
      Filter{count > 0 && <Badge>{count}</Badge>}
    </Button>
  );
}
