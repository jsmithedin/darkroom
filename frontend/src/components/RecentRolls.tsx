import { useState } from "react";
import { type Roll, useRecentRolls } from "../api/rolls";
import { RollForm } from "./RollForm";

function RollCard({ roll }: { roll: Roll }) {
  const [editing, setEditing] = useState(false);
  if (editing) {
    return (
      <li>
        <RollForm roll={roll} onDone={() => setEditing(false)} />
      </li>
    );
  }
  return (
    <li>
      <div className="row spread">
        <strong>{roll.film.name}</strong>
        <span className="small">{roll.dev_date}</span>
      </div>
      <div>
        {roll.camera.name}
        {roll.lenses.length ? ` · ${roll.lenses.map((l) => l.name).join(" + ")}` : ""} · {roll.format.name}
      </div>
      <div className="small">
        EI {roll.ei} ({roll.stops_vs_box} stops) · {roll.developer.name}
        {roll.dev_time_min !== null ? ` · ${roll.dev_time_min} min` : ""}
        {roll.filter ? ` · ${roll.filter.name}` : ""}
      </div>
      {roll.subject && <div>{roll.subject}</div>}
      {roll.notes && <div className="small">{roll.notes}</div>}
      <div className="row">
        <button type="button" className="button" onClick={() => setEditing(true)}>
          Edit
        </button>
      </div>
    </li>
  );
}

export function RecentRolls() {
  const rolls = useRecentRolls();
  const items = rolls.data?.pages.flatMap((p) => p.items) ?? [];
  const total = rolls.data?.pages.at(-1)?.total ?? 0;

  return (
    <section aria-label="Recent rolls">
      <h2>Recent rolls</h2>
      {rolls.isPending && <p>Loading…</p>}
      {rolls.isError && (
        <p role="alert" className="error">
          {rolls.error.message}
        </p>
      )}
      {rolls.data && items.length === 0 && <p>No rolls logged yet.</p>}
      <ul className="cards">
        {items.map((r) => <RollCard key={r.id} roll={r} />)}
      </ul>
      {rolls.hasNextPage && (
        <button
          type="button"
          className="button"
          disabled={rolls.isFetchingNextPage}
          onClick={() => rolls.fetchNextPage()}
        >
          Show more ({total - items.length} older)
        </button>
      )}
    </section>
  );
}
