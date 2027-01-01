import { Fragment } from "react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FILM_TYPE_LABELS, useRefItems } from "../../api/reference";
import type { BoxedFilm } from "../../filmboxes/FilmBox";

// Film types, sources and exposures arrive as codes.
const LABELS: Record<string, string> = { ...FILM_TYPE_LABELS, factory: "Factory roll", bulk: "Loaded from bulk", pushed: "Pushed", box: "Box speed", pulled: "Pulled" };

export function named<T extends { name: string }>(rows: T[] | undefined): T[] {
  return (rows ?? []).map((row) => ({ ...row, name: LABELS[row.name] ?? row.name }));
}

/** Films and cameras get lists of their own; these are the smaller tallies, in this order. */
export const SMALLER: { key: string; title: string }[] = [
  { key: "format", title: "Formats" },
  { key: "type", title: "Film type" },
  { key: "developer", title: "Developers" },
  { key: "source", title: "Source" },
];

/** How many films or cameras show before "Show all". */
export const FIRST_FEW = 8;

export function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

/** Roughly how long a number of days is, in the unit that suits it. */
export function duration(days: number): string {
  if (days < 14) return plural(days, "day");
  if (days <= 91) return plural(Math.round(days / 7), "week");
  if (days < 730) return plural(Math.round(days / 30.44), "month");
  return plural(Math.round(days / 365), "year");
}

/** Finds the film for a row, for the tint of a box with no drawing. */
export function useBoxedFilm(): (row: { id: string | null; name: string }) => BoxedFilm {
  const films = useRefItems("films", { includeArchived: true });
  return (row) => ({ name: row.name, type: films.data?.find((f) => f.id === row.id)?.type });
}

export function Failed({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <Alert variant="destructive">
      <p>
        Could not load {what}.
        <Button className="px-1.5 text-current" variant="link" onClick={onRetry}>
          Try again
        </Button>
      </p>
    </Alert>
  );
}

/** Names with their counts on one line, the counts standing out: "120" is a name here too. */
export function Counts({ rows }: { rows: [name: string, count: number][] }) {
  if (rows.length === 0) return "No rolls.";
  return rows.map(([name, count], i) => (
    <Fragment key={name}>
      {i > 0 && " · "}
      <span className="muted">{name}</span> <strong>{count}</strong>
    </Fragment>
  ));
}
