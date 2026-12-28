import { Link } from "react-router-dom";
import { type CompareRow, type YearComparison, useSpend, useYearComparison } from "../../api/stats";
import { MONTHS, MonthlyChart } from "../../components/MonthlyChart";
import { formatDay, formatPounds } from "../../lib/format";
import { CompareTable } from "./CompareTable";
import { FIRST_FEW, Failed, SMALLER, Switch, named, useBoxedFilm } from "./shared";
import { useAddress } from "./useAddress";

/** Left out until something has a price: a table of zeros says nothing. */
function SpendPanel() {
  const spend = useSpend();
  const priced = spend.data?.some((y) => y.purchases_pence > 0 || y.bulk_pence > 0);
  if (!spend.isError && !priced) return null;
  return (
    <section aria-label="Spend">
      <h2>Spend</h2>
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

function totals(c: YearComparison): CompareRow[] {
  const row = (name: string, counts: number[]) => ({ id: null, name, counts, change: counts[0] - counts[1] });
  return [
    row("Rolls", c.years.map((y) => y.rolls)),
    row("Films used", c.years.map((y) => y.films)),
    row("Cameras used", c.years.map((y) => y.cameras)),
  ];
}

function Comparison({ c }: { c: YearComparison }) {
  const boxed = useBoxedFilm();
  const years = c.years.map((y) => y.year);
  if (years.length < 2) {
    return (
      <p className="muted">
        Nothing to compare yet. Past years appear here once there are rolls in more than one.
      </p>
    );
  }
  if (c.years.every((y) => y.rolls === 0)) {
    return (
      <p className="muted">
        No rolls up to {formatDay(c.today, years[0])} in any of these years. Whole years shows their full figures.
      </p>
    );
  }
  return (
    <>
      <CompareTable title="Totals" years={years} rows={totals(c)} />
      <section aria-label="Rolls over the year">
        <MonthlyChart
          start="total"
          series={c.years.map((y) => ({
            label: String(y.year),
            counts: y.monthly.map((m) => m.count),
            cumulative: y.monthly.map((m) => m.cumulative),
          }))}
          labels={MONTHS}
          label={`Rolls per month in ${years.join(", ")}`}
        />
      </section>
      <div className="dashboard-ledger">
        <CompareTable title="Films" years={years} rows={c.breakdowns.film ?? []} films={boxed} limit={FIRST_FEW} />
        <CompareTable title="Cameras" years={years} rows={c.breakdowns.camera ?? []} limit={FIRST_FEW} />
        {SMALLER.map(({ key, title }) => (
          <CompareTable key={key} title={title} years={years} rows={named(c.breakdowns[key])} />
        ))}
      </div>
    </>
  );
}

/** This year beside the ones before it, counted to the same date unless whole years are asked for. */
export function PastYears() {
  const [count, setCount] = useAddress("count", ["date", "whole"]);
  const comparison = useYearComparison(count === "whole");
  const c = comparison.data;
  const year = c && Number(c.today.slice(0, 4));
  return (
    <>
      <div>
        <Switch
          label="Days counted"
          options={[
            { value: "date", text: `Up to ${c ? formatDay(c.today, year) : "today"}` },
            { value: "whole", text: "Whole years" },
          ]}
          value={count}
          onChange={setCount}
        />
        {c?.whole_years && <p className="small">{year} so far, against whole earlier years</p>}
      </div>
      {comparison.isPending && <p>Loading…</p>}
      {comparison.isError && <Failed what="the comparison" onRetry={() => void comparison.refetch()} />}
      {c && <Comparison c={c} />}
      <SpendPanel />
    </>
  );
}
