import { type CSSProperties, type ReactNode, useState } from "react";
import { Link } from "react-router-dom";
import { Button } from "@/components/ui/button";
import type { BreakdownRow } from "../api/stats";
import { type BoxedFilm, FilmBox, filmAccent } from "../filmboxes/FilmBox";

/**
 * Horizontal bars in CSS; the longest bar is full width and the rest scale to it. With `films`
 * the rows are films: each gets its box, and its bar takes the film's own colour. With `limit` only
 * the first rows show until asked for the rest.
 */
export function Breakdown({
  title,
  rows,
  films,
  limit = Infinity,
  link,
  children,
}: {
  title: string;
  rows: BreakdownRow[];
  /** Looks up the film for a row, for the tint of a box with no drawing. */
  films?: (row: BreakdownRow) => BoxedFilm;
  limit?: number;
  /** Where a row's name leads. */
  link?: (row: BreakdownRow) => string;
  /** Goes between the title and the bars. */
  children?: ReactNode;
}) {
  const [all, setAll] = useState(false);
  const max = Math.max(1, ...rows.map((r) => r.count));
  return (
    <section aria-label={title}>
      <h2>{title}</h2>
      {children}
      {rows.length === 0 ? (
        !children && <p className="muted">No rolls.</p>
      ) : (
        <ul className="bars">
          {(all ? rows : rows.slice(0, limit)).map((r) => (
            <li
              key={`${r.id}:${r.name}`}
              style={films && ({ "--film": filmAccent(films(r).name) } as CSSProperties)}
            >
              {films && <FilmBox film={films(r)} />}
              <span className="bar-label">{link ? <Link to={link(r)}>{r.name}</Link> : r.name}</span>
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
      {rows.length > limit && (
        <Button className="mt-3 -ml-2.5" variant="ghost" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${rows.length}`}
        </Button>
      )}
    </section>
  );
}
