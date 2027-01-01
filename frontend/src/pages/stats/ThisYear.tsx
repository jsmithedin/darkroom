import type { UseQueryResult } from "@tanstack/react-query";
import { Link, useNavigate } from "react-router-dom";
import { buttonVariants } from "@/components/ui/button";
import { FILM_TYPE_LABELS, type FilmType } from "../../api/reference";
import {
  type BreakdownRow,
  type Period,
  type PeriodStats,
  useCameraIdle,
  useLensIdle,
  usePeriodStats,
  useStockCover,
} from "../../api/stats";
import { type LowStockItem, type StockRow, useLowStock, useStock } from "../../api/stock";
import { Breakdown } from "../../components/Breakdown";
import { Loading } from "../../components/Loading";
import { MONTHS, MonthlyChart, type Split } from "../../components/MonthlyChart";
import { Choice } from "../../components/Choice";
import { FilmBox } from "../../filmboxes/FilmBox";
import { formatDay } from "../../lib/format";
import { Counts, FIRST_FEW, Failed, SMALLER, duration, named, plural, useBoxedFilm } from "./shared";
import { useAddress } from "./useAddress";

const PERIODS: { value: Period; text: string }[] = [
  { value: "year", text: "Calendar year" },
  { value: "last12", text: "Last 12 months" },
];

/** What the tab opens on. A year that has just begun has little to show. */
const opensOn = (): Period => (new Date().getMonth() < 3 ? "last12" : "year");

/** The year is compared with the same date last year, the last 12 months with the 12 before. */
function headline(s: PeriodStats): string {
  const year = Number(s.start.slice(0, 4));
  const diff = s.total - s.previous_total;
  const [when, before] =
    s.period === "year"
      ? [`in ${year}`, `at this point in ${year - 1}`]
      : ["in the last 12 months", "in the 12 before"];
  const compared = diff === 0 ? `the same as ${before}` : `${Math.abs(diff)} ${diff > 0 ? "more" : "fewer"} than ${before}`;
  return `${plural(s.total, "roll")} ${when}, ${compared}`;
}

type Point = PeriodStats["points"][number];

/** Each part keeps its place, and so its shade, whichever is used the most. */
const FORMAT_ORDER = ["35mm", "120", "110"];
const TYPE_ORDER = ["bw", "colour", "slide"];

function split(text: string, points: Point[], rows: (p: Point) => BreakdownRow[], order: string[]): Split {
  const place = (name: string) => (order.includes(name) ? order.indexOf(name) : order.length);
  const names = [...new Set(points.flatMap((p) => rows(p).map((row) => row.name)))].sort((a, b) => place(a) - place(b));
  const labels = named(names.map((name) => ({ name })));
  return {
    text,
    parts: names.map((name, i) => ({
      label: labels[i].name,
      counts: points.map((p) => rows(p).find((row) => row.name === name)?.count ?? 0),
    })),
  };
}

/** The rolls of a month in History, without the days before or after the period. */
function monthLink(s: PeriodStats, { year, month }: Point): string {
  const iso = (day: number) => `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
  const [first, last] = [iso(1), iso(new Date(year, month, 0).getDate())];
  return `/rolls?${new URLSearchParams({ from: first < s.start ? s.start : first, to: last > s.end ? s.end : last })}`;
}

function Activity({ s }: { s: PeriodStats }) {
  const navigate = useNavigate();
  const isYear = s.period === "year";
  const name = isYear ? s.start.slice(0, 4) : "the last 12 months";
  return (
    <div className="activity">
      <p className="headline">{headline(s)}</p>
      <section aria-label="Rolls per month">
        <MonthlyChart
          series={[
            {
              label: isYear ? name : "Last 12 months",
              counts: s.points.map((p) => p.count),
              cumulative: s.points.map((p) => p.cumulative),
            },
          ]}
          labels={s.points.map((p) => (isYear ? MONTHS[p.month - 1] : `${MONTHS[p.month - 1]} ${p.year}`))}
          label={`Rolls per month in ${name}`}
          splits={
            s.total > 0
              ? [
                  split("Format", s.points, (p) => p.formats, FORMAT_ORDER),
                  split("Type", s.points, (p) => p.types, TYPE_ORDER),
                ]
              : []
          }
          onMonth={(i) => navigate(monthLink(s, s.points[i]))}
        />
      </section>
      {/* What a click on the chart does, for the keyboard and screen readers: seen once it has the focus. */}
      <ul aria-label="Rolls of each month" className="sr-only focus-within:not-sr-only focus-within:mt-3 focus-within:flex focus-within:list-none focus-within:flex-wrap focus-within:gap-x-4 focus-within:p-0">
        {s.points.filter((p) => p.count > 0).map((p) => (
          <li key={`${p.year}-${p.month}`}>
            <Link className="inline-flex min-h-touch items-center" to={monthLink(s, p)}>
              {MONTHS[p.month - 1]} {p.year}, {plural(p.count, "roll")}
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** "None left", or how long the rest lasts at the pace of the last twelve months. */
function remaining(item: LowStockItem): string {
  const spool = item.on_bulk_spool ? ", film on a bulk spool" : "";
  if (item.rolls_remaining <= 0) return `None left${spool}`;
  return `${item.rolls_remaining} left, about ${duration(item.days_of_stock)}${spool}`;
}

function LowPanel() {
  const low = useLowStock();
  return (
    <section aria-label="Running low">
      <h2>Running low</h2>
      {low.isPending && <Loading rows={2} boxed />}
      {low.isError && <Failed what="what is running low" onRetry={() => void low.refetch()} />}
      {low.data?.length === 0 && <p className="muted">Nothing running low.</p>}
      <ul className="boxed-rows">
        {low.data?.map((item) => (
          <li key={`${item.film.id}:${item.format.id}`}>
            <FilmBox film={item.film} format={item.format.name} />
            <div>
              {item.film.name} <span className="muted">{item.format.name}</span>
              <div className="small">{remaining(item)}</div>
            </div>
          </li>
        ))}
      </ul>
      <Link className={buttonVariants({ variant: "ghost", className: "mt-3 -ml-2.5" })} to="/stock">
        See stock
      </Link>
    </section>
  );
}

function sum(rows: StockRow[], key: (row: StockRow) => string): [string, number][] {
  const totals = new Map<string, number>();
  for (const row of rows) totals.set(key(row), (totals.get(key(row)) ?? 0) + row.rolls);
  return [...totals].sort((a, b) => b[1] - a[1]);
}

function StockPanel() {
  const stock = useStock(false);
  const cover = useStockCover();
  const lasts = (type: string) => cover.data?.find((row) => row.type === type)?.days_of_stock;
  const rows = stock.data ?? [];
  return (
    <section aria-label="In stock">
      <h2>In stock</h2>
      {stock.isPending && <Loading />}
      {stock.isError && <Failed what="the stock" onRetry={() => void stock.refetch()} />}
      {stock.data && (
        <>
          <p className="big-number">{plural(rows.reduce((n, row) => n + row.rolls, 0), "roll")}</p>
          {rows.length > 0 && (
            <>
              <p>
                <Counts rows={sum(rows, (row) => row.format.name)} />
              </p>
              <ul className="plain">
                {sum(rows, (row) => row.film.type).map(([type, rolls]) => {
                  const days = lasts(type);
                  return (
                    <li key={type}>
                      <span>
                        <span className="muted">{FILM_TYPE_LABELS[type as FilmType]}</span> <strong>{rolls}</strong>
                      </span>
                      {days != null && <span className="small">about {duration(days)}</span>}
                    </li>
                  );
                })}
              </ul>
              {cover.isError ? (
                <Failed what="how long it lasts" onRetry={() => void cover.refetch()} />
              ) : (
                <p className="small mt-2">At the pace of the last 12 months, without bulk film.</p>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}

/** The five that have waited the longest. */
function IdlePanel({
  what,
  query,
}: {
  what: "cameras" | "lenses";
  query: UseQueryResult<{ name: string; last_used: string | null }[]>;
}) {
  const title = what === "cameras" ? "Cameras not used lately" : "Lenses not used lately";
  return (
    <section aria-label={title}>
      <h3>Longest since last used</h3>
      {query.isPending && <Loading />}
      {query.isError && <Failed what={`the ${what}`} onRetry={() => void query.refetch()} />}
      {query.data?.length === 0 && <p className="muted">No {what} yet.</p>}
      <ul className="plain">
        {query.data?.slice(0, 5).map((item) => (
          <li key={item.name}>
            {item.name} <span className="muted shrink-0">{item.last_used ? formatDay(item.last_used) : "never used"}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function PushedPanel({ s }: { s: PeriodStats }) {
  const boxed = useBoxedFilm();
  const at = (film: PeriodStats["off_box"][number]) => `${film.name} at ${film.ei}, ${film.stops}`;
  const names = new Map(s.off_box.map((film) => [at(film), film.name]));
  return (
    <Breakdown
      title="Pushed and pulled"
      rows={s.off_box.map((film) => ({ id: film.film_id, name: at(film), count: film.count }))}
      films={(row) => boxed({ id: row.id, name: names.get(row.name) ?? row.name })}
      limit={FIRST_FEW}
    >
      <p>
        <Counts rows={named(s.breakdowns.exposure).map((r) => [r.name, r.count])} />
      </p>
    </Breakdown>
  );
}

function Also({ s }: { s: PeriodStats }) {
  return (
    <section aria-label="Also">
      <h2>Also</h2>
      <dl className="facts">
        {SMALLER.map(({ key, title }) => (
          <div key={key}>
            <dt>{title}</dt>
            <dd>
              <Counts rows={named(s.breakdowns[key]).map((r) => [r.name, r.count])} />
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** How this year is going, or the last 12 months, with the stock as it is today. */
export function ThisYear() {
  const [period, setPeriod] = useAddress<Period>("period", opensOn() === "year" ? ["year", "last12"] : ["last12", "year"]);
  const cameras = useCameraIdle();
  const lenses = useLensIdle();
  const stats = usePeriodStats(period);
  const boxed = useBoxedFilm();
  const s = stats.data;
  const rolls = (kind: "film" | "camera") => (row: { id: string | null }) =>
    `/rolls?${new URLSearchParams({ [kind]: row.id ?? "", from: s?.start ?? "", to: s?.end ?? "" })}`;

  return (
    <>
      <Choice label="Months counted" options={PERIODS} value={period} onChange={setPeriod} />
      {stats.isPending && <Loading rows={5} />}
      {stats.isError && <Failed what="the tallies" onRetry={() => void stats.refetch()} />}
      {s && <Activity s={s} />}
      <div className="dashboard-ledger">
        <LowPanel />
        <StockPanel />
      </div>
      <div className="dashboard-ledger">
        {s && (
          <Breakdown title="Films" rows={s.breakdowns.film ?? []} films={boxed} limit={FIRST_FEW} link={rolls("film")} />
        )}
        <div>
          {s && <Breakdown title="Cameras" rows={s.breakdowns.camera ?? []} limit={FIRST_FEW} link={rolls("camera")} />}
          <IdlePanel what="cameras" query={cameras} />
        </div>
      </div>
      <div className="dashboard-ledger">
        <div>
          {s && <Breakdown title="Lenses" rows={s.breakdowns.lens ?? []} limit={FIRST_FEW} />}
          <IdlePanel what="lenses" query={lenses} />
        </div>
        {s && <PushedPanel s={s} />}
      </div>
      {s && <Also s={s} />}
    </>
  );
}
