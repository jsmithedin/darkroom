import { useState } from "react";
import type { CompareRow } from "../../api/stats";
import { type BoxedFilm, FilmBox } from "../../filmboxes/FilmBox";

/** Plain text, with no colour for up or down: fewer rolls is not a fault. */
function signed(change: number | null): string {
  if (change === null) return "–";
  return change > 0 ? `+${change}` : String(change);
}

/**
 * Counts with a column per year, newest first. The change since last year comes straight after last
 * year, so a phone shows it without scrolling; older years follow.
 */
export function CompareTable({
  title,
  years,
  rows,
  films,
  limit = Infinity,
}: {
  title: string;
  years: number[];
  rows: CompareRow[];
  films?: (row: CompareRow) => BoxedFilm;
  limit?: number;
}) {
  const [all, setAll] = useState(false);
  const [thisYear, lastYear, ...older] = years;
  return (
    <div>
      <div className="scroll-x">
        <table className="compare" aria-label={title}>
          <thead>
            <tr>
              <th scope="col">{title}</th>
              <th scope="col">{thisYear}</th>
              <th scope="col">{lastYear}</th>
              <th scope="col">Change</th>
              {older.map((year) => (
                <th key={year} scope="col">
                  {year}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {(all ? rows : rows.slice(0, limit)).map((row) => (
              <tr key={row.id ?? row.name}>
                <th scope="row">
                  {films ? (
                    <span className="with-box">
                      <FilmBox film={films(row)} />
                      {row.name}
                    </span>
                  ) : (
                    row.name
                  )}
                </th>
                <td>{row.counts[0]}</td>
                <td>{row.counts[1]}</td>
                <td>{signed(row.change)}</td>
                {older.map((year, i) => (
                  <td key={year}>{row.counts[i + 2]}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {rows.length > limit && (
        <button type="button" className="button quiet" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${rows.length}`}
        </button>
      )}
    </div>
  );
}
