import { useState } from "react";
import { Link } from "react-router-dom";
import { Alert } from "@/components/ui/alert";
import { Button, buttonVariants } from "@/components/ui/button";
import { type Roll, useRollPages } from "../api/rolls";
import { FilmBox } from "../filmboxes/FilmBox";
import { formatDay } from "../lib/format";
import { Loading } from "./Loading";
import { RollForm } from "./RollForm";

export function RollCard({ roll }: { roll: Roll }) {
  const [editing, setEditing] = useState(false);
  if (editing) {
    return (
      <li>
        <RollForm roll={roll} onDone={() => setEditing(false)} />
      </li>
    );
  }
  // What was photographed is what you remember a roll by; the film's name stands in without one.
  return (
    <li className="boxed">
      <FilmBox film={roll.film} format={roll.format.name} />
      <div className="record">
        <div className="record-head">
          <strong>{roll.subject ?? roll.film.name}</strong>
          <Button variant="ghost" onClick={() => setEditing(true)}>
            Edit
          </Button>
        </div>
        <p className="small">
          {roll.subject && <><span>{roll.film.name}</span>, </>}
          {roll.format.name}, {roll.camera.name}
          {roll.lenses.length > 0 && `, ${roll.lenses.map((l) => l.name).join(" + ")}`}
        </p>
        <p className="small">
          EI {roll.ei}
          {roll.stops_vs_box !== "0" && ` (${roll.stops_vs_box} stops)`}, {roll.developer.name}
          {roll.dev_time_min !== null && `, ${roll.dev_time_min} min`}
          {roll.filter && `, ${roll.filter.name} filter`}
        </p>
        {roll.notes && <p className="small">{roll.notes}</p>}
        <p className="small">
          <time dateTime={roll.dev_date}>{formatDay(roll.dev_date)}</time>
        </p>
      </div>
    </li>
  );
}

export function RecentRolls() {
  const rolls = useRollPages();
  const items = rolls.data?.pages.flatMap((p) => p.items) ?? [];
  const total = rolls.data?.pages.at(-1)?.total ?? 0;

  return (
    <section aria-label="Recent rolls">
      <div className="section-head">
        <h2>Recent rolls</h2>
        <Link className={buttonVariants({ variant: "secondary" })} to="/rolls">
          Search all rolls
        </Link>
      </div>
      {rolls.isPending && <Loading boxed />}
      {rolls.isError && (
        <Alert variant="destructive">{rolls.error.message}</Alert>
      )}
      {rolls.data && items.length === 0 && <p>No rolls logged yet.</p>}
      <ul className="cards">
        {items.map((r) => <RollCard key={r.id} roll={r} />)}
      </ul>
      {rolls.hasNextPage && (
        <Button
          variant="secondary"
          disabled={rolls.isFetchingNextPage}
          onClick={() => rolls.fetchNextPage()}
        >
          Show more ({total - items.length} older)
        </Button>
      )}
    </section>
  );
}
