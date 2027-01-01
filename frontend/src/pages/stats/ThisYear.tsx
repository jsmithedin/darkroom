import { Link } from "react-router-dom";
import { buttonVariants } from "@/components/ui/button";
import { FILM_TYPE_LABELS } from "../../api/reference";
import { type Period, type PeriodStats, useCameraIdle, usePeriodStats } from "../../api/stats";
import { type LowStockItem, type StockRow, useLowStock, useStock } from "../../api/stock";
import { Breakdown } from "../../components/Breakdown";
import { Loading } from "../../components/Loading";
import { MONTHS, MonthlyChart } from "../../components/MonthlyChart";
import { Choice } from "../../components/Choice";
import { FilmBox } from "../../filmboxes/FilmBox";
import { formatDay } from "../../lib/format";
import { Counts, FIRST_FEW, Failed, SMALLER, named, plural, useBoxedFilm } from "./shared";
import { useAddress } from "./useAddress";

const PERIODS: { value: Period; text: string }[] = [
  { value: "year", text: "Calendar year" },
  { value: "last12", text: "Last 12 months" },
];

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

function Activity({ s }: { s: PeriodStats }) {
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
        />
      </section>
    </div>
  );
}

/** "None left", or how long the rest lasts at the pace of the last twelve months. */
function remaining(item: LowStockItem): string {
  const spool = item.on_bulk_spool ? ", film on a bulk spool" : "";
  if (item.rolls_remaining <= 0) return `None left${spool}`;
  const days = item.days_of_stock;
  const time = days < 14 ? plural(days, "day") : plural(Math.round(days / 7), "week");
  return `${item.rolls_remaining} left, about ${time}${spool}`;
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
              <p>
                <Counts rows={sum(rows, (row) => FILM_TYPE_LABELS[row.film.type])} />
              </p>
            </>
          )}
        </>
      )}
    </section>
  );
}

function IdlePanel() {
  const idle = useCameraIdle();
  return (
    <section aria-label="Cameras not used lately">
      <h3>Longest since last used</h3>
      {idle.isPending && <Loading />}
      {idle.isError && <Failed what="the cameras" onRetry={() => void idle.refetch()} />}
      {idle.data?.length === 0 && <p className="muted">No cameras yet.</p>}
      <ul className="plain">
        {idle.data?.slice(0, 5).map((c) => (
          <li key={c.camera_id}>
            {c.name} <span className="muted">{c.last_used ? formatDay(c.last_used) : "never used"}</span>
          </li>
        ))}
      </ul>
    </section>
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
  const [period, setPeriod] = useAddress("period", ["year", "last12"]);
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
          <IdlePanel />
        </div>
      </div>
      {s && <Also s={s} />}
    </>
  );
}
