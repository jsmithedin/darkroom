import { useState } from "react";
import { useSearchParams } from "react-router-dom";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { type Roll, useRollPages } from "../api/rolls";
import { FilterButton } from "../components/FilterButton";
import { Loading } from "../components/Loading";
import { RefSelect } from "../components/RefSelect";
import { RollCard } from "../components/RecentRolls";
import { formatMonth } from "../lib/format";

const FILTERS = ["from", "to", "film", "camera", "developer", "source", "q"] as const;
type Filter = (typeof FILTERS)[number];

/** The rolls arrive newest first, so each month is one run of them. */
function byMonth(rolls: Roll[]): [string, Roll[]][] {
  const months: [string, Roll[]][] = [];
  for (const roll of rolls) {
    const title = formatMonth(roll.dev_date);
    const last = months.at(-1);
    if (last?.[0] === title) last[1].push(roll);
    else months.push([title, [roll]]);
  }
  return months;
}

export function Rolls() {
  // The filters live in the address, so a filtered view survives a reload and can be linked to.
  const [params, setParams] = useSearchParams();
  const value = (key: Filter) => params.get(key) ?? "";
  const filters = Object.fromEntries(FILTERS.map((k) => [k, value(k)]).filter(([, v]) => v));
  const count = Object.keys(filters).length;
  const [filtering, setFiltering] = useState(count > 0);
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
    <div className="wide">
      <header className="page-head">
        <div>
          <h1>History</h1>
          {rolls.data && (
            <p className="muted" role="status">
              {total === 0 ? "No rolls match." : `${total} ${total === 1 ? "roll" : "rolls"}`}
            </p>
          )}
        </div>
        <div className="actions">
          <FilterButton
            open={filtering}
            count={count}
            controls="roll-filters"
            onToggle={() => setFiltering(!filtering)}
          />
        </div>
      </header>
      <form
        id="roll-filters"
        className="stack panel filter-panel"
        aria-label="Filter rolls"
        hidden={!filtering}
        onSubmit={(e) => e.preventDefault()}
      >
        <Label>
          Search subject and notes
          <Input type="search" value={value("q")} maxLength={200} onChange={(e) => set("q", e.target.value)} />
        </Label>
        <div className="row">
          <Label>
            From
            <Input type="date" value={value("from")} onChange={(e) => set("from", e.target.value)} />
          </Label>
          <Label>
            To
            <Input type="date" value={value("to")} onChange={(e) => set("to", e.target.value)} />
          </Label>
        </div>
        <div className="row">
          <RefSelect kind="films" label="Film" value={value("film")} onChange={(v) => set("film", v)} emptyLabel="Any" showArchived />
          <RefSelect kind="cameras" label="Camera" value={value("camera")} onChange={(v) => set("camera", v)} emptyLabel="Any" showArchived />
          <RefSelect kind="developers" label="Developer" value={value("developer")} onChange={(v) => set("developer", v)} emptyLabel="Any" showArchived />
          <Label>
            Source
            <NativeSelect value={value("source")} onChange={(e) => set("source", e.target.value)}>
              <NativeSelectOption value="">Any</NativeSelectOption>
              <NativeSelectOption value="factory">Factory roll</NativeSelectOption>
              <NativeSelectOption value="bulk">Loaded from bulk</NativeSelectOption>
            </NativeSelect>
          </Label>
        </div>
        {count > 0 && (
          <div className="actions">
            <Button variant="secondary" onClick={() => setParams({}, { replace: true })}>
              Clear filters
            </Button>
          </div>
        )}
      </form>

      {rolls.isPending && <Loading rows={6} boxed />}
      {rolls.isError && (
        <Alert variant="destructive">{rolls.error.message}</Alert>
      )}
      {byMonth(items).map(([title, group]) => (
        <section key={title} aria-label={title}>
          <h2>{title}</h2>
          <ul className="cards">
            {group.map((r) => (
              <RollCard key={r.id} roll={r} />
            ))}
          </ul>
        </section>
      ))}
      {rolls.hasNextPage && (
        <Button
          variant="secondary"
          disabled={rolls.isFetchingNextPage}
          onClick={() => rolls.fetchNextPage()}
        >
          Show more ({total - items.length} older)
        </Button>
      )}
    </div>
  );
}
