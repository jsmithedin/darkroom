import { Link } from "react-router-dom";
import { useSpend } from "../../api/stats";
import { formatPounds } from "../../lib/format";
import { Failed } from "./shared";

function SpendPanel() {
  const spend = useSpend();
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

export function PastYears() {
  return <SpendPanel />;
}
