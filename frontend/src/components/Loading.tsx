import { Skeleton } from "@/components/ui/skeleton";

/** Holds the space of the rows to come, so that the page does not jump when they arrive. */
export function Loading({ rows = 3, boxed = false }: {
  rows?: number;
  /** The rows are films, each with its box. */
  boxed?: boolean;
}) {
  return (
    <div className="relative">
      <p className="sr-only">Loading…</p>
      <div aria-hidden="true" className="grid gap-5 py-3">
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} className="flex items-center gap-3.5">
            {boxed && <Skeleton className="h-10 w-15 shrink-0 rounded-[3px]" />}
            <div className="grid flex-1 gap-2">
              <Skeleton className="h-4 w-3/5 max-w-56" />
              <Skeleton className="h-3 w-4/5 max-w-80" />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
