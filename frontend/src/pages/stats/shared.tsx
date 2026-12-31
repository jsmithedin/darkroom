import { Fragment } from "react";
import { FILM_TYPE_LABELS, useRefItems } from "../../api/reference";
import type { BoxedFilm } from "../../filmboxes/FilmBox";

// Film types and sources arrive as codes.
const LABELS: Record<string, string> = { ...FILM_TYPE_LABELS, factory: "Factory roll", bulk: "Loaded from bulk" };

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

/** Finds the film for a row, for the tint of a box with no drawing. */
export function useBoxedFilm(): (row: { id: string | null; name: string }) => BoxedFilm {
  const films = useRefItems("films", { includeArchived: true });
  return (row) => ({ name: row.name, type: films.data?.find((f) => f.id === row.id)?.type });
}

export function Failed({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <p role="alert" className="error">
      Could not load {what}.{" "}
      <button type="button" className="link" onClick={onRetry}>
        Try again
      </button>
    </p>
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

/** Two or more views of the same figures, one of them pressed. */
export function Switch<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: { value: T; text: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <div className="switch" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} type="button" className="tab" aria-pressed={o.value === value} onClick={() => onChange(o.value)}>
          {o.text}
        </button>
      ))}
    </div>
  );
}
