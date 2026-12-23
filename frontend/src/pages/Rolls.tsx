import { useSearchParams } from "react-router-dom";
import { useRollPages } from "../api/rolls";
import { RefSelect } from "../components/RefSelect";
import { RollCard } from "../components/RecentRolls";

const FILTERS = ["from", "to", "film", "camera", "developer", "source", "q"] as const;
type Filter = (typeof FILTERS)[number];

export function Rolls() {
  // The filters live in the address, so a filtered view survives a reload and can be linked to.
  const [params, setParams] = useSearchParams();
  const value = (key: Filter) => params.get(key) ?? "";
  const filters = Object.fromEntries(FILTERS.map((k) => [k, value(k)]).filter(([, v]) => v));
  const rolls = useRollPages(filters);
  const items = rolls.data?.pages.flatMap((p) => p.items) ?? [];
  const total = rolls.data?.pages.at(-1)?.total ?? 0;

  function set(key: Filter, next: string) {
    setParams(
      (current) => {
        const updated = new URLSearchParams(current);
        if (next) updated.set(key, next);
        else updated.delete(key);
        return updated;
      },
      { replace: true },
    );
  }

  return (
    <>
      <h1>Roll history</h1>
      <form className="stack panel" aria-label="Filter rolls" onSubmit={(e) => e.preventDefault()}>
        <label>
          Search subject and notes
          <input type="search" value={value("q")} maxLength={200} onChange={(e) => set("q", e.target.value)} />
        </label>
        <div className="row">
          <label>
            From
            <input type="date" value={value("from")} onChange={(e) => set("from", e.target.value)} />
          </label>
          <label>
            To
            <input type="date" value={value("to")} onChange={(e) => set("to", e.target.value)} />
          </label>
        </div>
        <div className="row">
          <RefSelect kind="films" label="Film" value={value("film")} onChange={(v) => set("film", v)} emptyLabel="Any" showArchived />
          <RefSelect kind="cameras" label="Camera" value={value("camera")} onChange={(v) => set("camera", v)} emptyLabel="Any" showArchived />
          <RefSelect kind="developers" label="Developer" value={value("developer")} onChange={(v) => set("developer", v)} emptyLabel="Any" showArchived />
          <label>
            Source
            <select value={value("source")} onChange={(e) => set("source", e.target.value)}>
              <option value="">Any</option>
              <option value="factory">Factory roll</option>
              <option value="bulk">Loaded from bulk</option>
            </select>
          </label>
        </div>
        {Object.keys(filters).length > 0 && (
          <button type="button" className="button" onClick={() => setParams({}, { replace: true })}>
            Clear filters
          </button>
        )}
      </form>

      {rolls.isPending && <p>Loading…</p>}
      {rolls.isError && (
        <p role="alert" className="error">
          {rolls.error.message}
        </p>
      )}
      {rolls.data && (
        <p role="status">
          {total === 0 ? "No rolls match." : `${total} ${total === 1 ? "roll" : "rolls"}`}
        </p>
      )}
      <ul className="cards">
        {items.map((r) => (
          <RollCard key={r.id} roll={r} />
        ))}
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
    </>
  );
}
