import { useState } from "react";
import { Link } from "react-router-dom";
import { FILM_TYPE_LABELS, useRefItems } from "../api/reference";
import { type BreakdownRow, type MonthPoint, type Stats, useCameraIdle, useSpend, useStats } from "../api/stats";
import { Breakdown } from "../components/Breakdown";
import { MONTHS, MonthlyChart, type Series } from "../components/MonthlyChart";
import { formatDay, formatPounds } from "../lib/format";

const BREAKDOWNS: { key: string; title: string }[] = [
  { key: "film", title: "Films" },
  { key: "camera", title: "Cameras" },
  { key: "developer", title: "Developers" },
  { key: "format", title: "Formats" },
  { key: "type", title: "Film type" },
  { key: "source", title: "Source" },
];

// Film types and sources arrive as codes.
const LABELS: Record<string, string> = { ...FILM_TYPE_LABELS, factory: "Factory roll", bulk: "Loaded from bulk" };

function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

// The stats endpoint accepts these years; the spend list is not bounded the same way.
const MIN_YEAR = 1900;
const MAX_YEAR = 2200;

function Failed({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <p role="alert" className="error">
      Could not load {what}.{" "}
      <button type="button" className="link" onClick={onRetry}>
        Try again
      </button>
    </p>
  );
}

function IdlePanel() {
  const idle = useCameraIdle();
  return (
    <section aria-label="Cameras not used lately">
      <h2>Longest since last used</h2>
      {idle.isPending && <p>Loading…</p>}
      {idle.isError && <Failed what="the cameras" onRetry={() => void idle.refetch()} />}
      {idle.data?.length === 0 && <p className="muted">No cameras yet.</p>}
      <ul className="plain">
        {idle.data?.slice(0, 5).map((c) => (
          <li key={c.camera_id}>
            {c.name}{" "}
            <span className="muted">
              {c.last_used ? formatDay(c.last_used) : "never used"}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function SpendPanel({ spend }: { spend: ReturnType<typeof useSpend> }) {
  return (
    <section aria-label="Spend">
      <h2>Spend</h2>
      {spend.isPending && <p>Loading…</p>}
      {spend.isError && <Failed what="the spend figures" onRetry={() => void spend.refetch()} />}
      {spend.data && (
        <div className="scroll-x">
          <table>
            <thead>
              <tr>
                <th>Year</th>
                <th>Film bought</th>
                <th>Bulk</th>
                <th>Rolls</th>
                <th>Per roll</th>
              </tr>
            </thead>
            <tbody>
              {spend.data.map((y) => (
                <tr key={y.year}>
                  <td>{y.year}</td>
                  <td>{formatPounds(y.purchases_pence)}</td>
                  <td>{formatPounds(y.bulk_pence)}</td>
                  <td>{y.rolls}</td>
                  <td>{y.cost_per_roll_pence === null ? "–" : formatPounds(y.cost_per_roll_pence)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <p className="small">
        Per roll is spend divided by rolls developed that year. Prices come from{" "}
        <Link to="/purchases">purchases</Link> and priced bulk spools.
      </p>
    </section>
  );
}

export function Dashboard() {
  // undefined means "the current year", as the server sees it in the configured timezone.
  const [chosen, setChosen] = useState<number | undefined>(undefined);
  const stats = useStats(chosen);
  const spend = useSpend();
  const s = stats.data;

  // The selector stays put whatever happens to the stats request, so a bad year can be left.
  const years = new Set<number>((spend.data ?? []).map((y) => y.year));
  if (s) years.add(s.year);
  if (chosen !== undefined) years.add(chosen);
  const options = [...years].filter((y) => y >= MIN_YEAR && y <= MAX_YEAR).sort((a, b) => b - a);
  const shown = chosen ?? s?.year;

  return (
    <div className="dashboard wide">
      <header className="page-head">
        <h1>Stats</h1>
        <label>
          Year
          <select
            value={shown ?? ""}
            onChange={(e) => setChosen(Number(e.target.value))}
            disabled={options.length === 0}
          >
            {options.map((y) => (
              <option key={y} value={y}>
                {y}
              </option>
            ))}
          </select>
        </label>
      </header>

      {stats.isPending && <p>Loading…</p>}
      {stats.isError && <Failed what="the statistics" onRetry={() => void stats.refetch()} />}
      {s && <YearResults s={s} current={chosen === undefined || chosen === new Date().getFullYear()} />}

      <div className="dashboard-ledger">
        <SpendPanel spend={spend} />
        <IdlePanel />
      </div>
    </div>
  );
}

/** This year is compared with the same date last year; a finished year with all of the one before. */
function comparison(s: Stats, current: boolean): string {
  const diff = s.ytd.this_year - s.ytd.last_year_to_date;
  const when = current ? `at this point in ${s.year - 1}` : `in ${s.year - 1}`;
  if (diff === 0) return `the same as ${when}`;
  return `${Math.abs(diff)} ${diff > 0 ? "more" : "fewer"} than ${when}`;
}

function line(year: number, points: MonthPoint[]): Series {
  return { label: String(year), counts: points.map((p) => p.count), cumulative: points.map((p) => p.cumulative) };
}

function YearResults({ s, current }: { s: Stats; current: boolean }) {
  const films = useRefItems("films", { includeArchived: true });
  const film = (row: BreakdownRow) => ({
    name: row.name,
    type: films.data?.find((f) => f.id === row.id)?.type,
  });
  return (
    <>
      <div className="activity">
        <section aria-label="Year to date">
          <p className="headline">
            {plural(s.ytd.this_year, "roll")} in {s.year}, {comparison(s, current)}
          </p>
        </section>
        <section aria-label="Rolls per month">
          <MonthlyChart
            series={[line(s.year, s.monthly), line(s.year - 1, s.previous_monthly)]}
            labels={MONTHS}
            label={`Rolls per month in ${s.year}, compared with ${s.year - 1}`}
          />
        </section>
      </div>
      <div className="breakdown-grid">
        {BREAKDOWNS.map(({ key, title }) => (
          <Breakdown
            key={key}
            title={title}
            rows={(s.breakdowns[key] ?? []).map((r) => ({ ...r, name: LABELS[r.name] ?? r.name }))}
            films={key === "film" ? film : undefined}
          />
        ))}
      </div>
    </>
  );
}
