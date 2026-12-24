import type { CSSProperties } from "react";
import type { BreakdownRow } from "../api/stats";
import { type BoxedFilm, FilmBox, filmAccent } from "../filmboxes/FilmBox";

/**
 * Horizontal bars in CSS; the longest bar is full width and the rest scale to it. With `films`
 * the rows are films: each gets its box, and its bar takes the film's own colour.
 */
export function Breakdown({
  title,
  rows,
  films,
}: {
  title: string;
  rows: BreakdownRow[];
  /** Looks up the film for a row, for the tint of a box with no drawing. */
  films?: (row: BreakdownRow) => BoxedFilm;
}) {
  const max = Math.max(1, ...rows.map((r) => r.count));
  return (
    <section aria-label={title}>
      <h2>{title}</h2>
      {rows.length === 0 ? (
        <p className="muted">No rolls.</p>
      ) : (
        <ul className="bars">
          {rows.map((r) => (
            <li
              key={r.id ?? r.name}
              style={films && ({ "--accent": filmAccent(r.name) } as CSSProperties)}
            >
              {films && <FilmBox film={films(r)} />}
              <span className="bar-label">{r.name}</span>
              <span className="bar-track">
                <span
                  className="bar-fill"
                  role="presentation"
                  data-testid="bar"
                  style={{ width: `${(r.count / max) * 100}%` }}
                />
              </span>
              <span className="bar-count">{r.count}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
