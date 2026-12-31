import { cn } from "cn";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { CompareRow } from "../../api/stats";
import { type BoxedFilm, FilmBox } from "../../filmboxes/FilmBox";

/** The first column stays put while the years scroll under it. */
const NAME = "sticky left-0 z-1 w-full min-w-36 bg-background";
const COUNT = "text-end whitespace-nowrap last:pr-0";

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
      <Table aria-label={title}>
        <TableHeader>
          <TableRow>
            <TableHead scope="col" className={cn(NAME, "text-[1.15rem] font-semibold text-foreground")}>
              {title}
            </TableHead>
            <TableHead scope="col" className={COUNT}>{thisYear}</TableHead>
            <TableHead scope="col" className={COUNT}>{lastYear}</TableHead>
            <TableHead scope="col" className={COUNT}>Change</TableHead>
            {older.map((year) => (
              <TableHead key={year} scope="col" className={COUNT}>
                {year}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {(all ? rows : rows.slice(0, limit)).map((row) => (
            <TableRow key={row.id ?? row.name}>
              <TableHead scope="row" className={cn(NAME, "align-middle text-[0.92rem] font-normal text-foreground")}>
                {films ? (
                  <span className="grid grid-cols-[48px_minmax(0,1fr)] items-center gap-3">
                    <FilmBox film={films(row)} />
                    {row.name}
                  </span>
                ) : (
                  row.name
                )}
              </TableHead>
              <TableCell className={cn(COUNT, "align-middle font-bold")}>{row.counts[0]}</TableCell>
              <TableCell className={cn(COUNT, "align-middle")}>{row.counts[1]}</TableCell>
              <TableCell className={cn(COUNT, "align-middle")}>{signed(row.change)}</TableCell>
              {older.map((year, i) => (
                <TableCell key={year} className={cn(COUNT, "align-middle")}>
                  {row.counts[i + 2]}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {rows.length > limit && (
        <Button className="mt-3 -ml-2.5" variant="ghost" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${rows.length}`}
        </Button>
      )}
    </div>
  );
}
