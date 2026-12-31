import { type CSSProperties, type FormEvent, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { CheckField } from "@/components/CheckField";
import {
  type FilmRef,
  type FilmType,
  type FormatRef,
  type LowStockItem,
  type StockRow,
  useBulkRolls,
  useCreateAdjustment,
  useLowStock,
  useStock,
} from "../api/stock";
import { BulkMeter } from "../components/BulkMeter";
import { ErrorNote } from "../components/ErrorNote";
import { FilterButton } from "../components/FilterButton";
import { Loading } from "../components/Loading";
import { RefSelect } from "../components/RefSelect";
import { Sheet } from "../components/Sheet";
import { Stocktake } from "../components/Stocktake";
import { todayLocal } from "../components/RollForm";
import { FilmBox, filmAccent, isLong } from "../filmboxes/FilmBox";

const TYPE_ORDER: FilmType[] = ["bw", "colour", "slide"];
const TYPE_LABEL: Record<FilmType, string> = {
  bw: "Black and white",
  colour: "Colour",
  slide: "Slide",
};

interface Target {
  film_id: string;
  format_id: string;
}

function RecountForm({ initial, row, onDone }: { initial: Target; row?: StockRow; onDone: () => void }) {
  const [filmId, setFilmId] = useState(initial.film_id);
  const [formatId, setFormatId] = useState(initial.format_id);
  const [counted, setCounted] = useState("");
  const adjust = useCreateAdjustment();

  function submit(e: FormEvent) {
    e.preventDefault();
    adjust.mutate(
      {
        film_id: filmId,
        format_id: formatId,
        counted: Number(counted),
        occurred_on: todayLocal(),
      },
      { onSuccess: onDone },
    );
  }

  return (
    <form onSubmit={submit} className="stack" aria-label="Recount stock">
      {row && <FilmBox film={row.film} format={row.format.name} />}
      <h2>Recount</h2>
      {row && <p className="muted">Darkroom has {plural(row.rolls, "roll")} of this.</p>}
      <RefSelect kind="films" label="Film" value={filmId} onChange={setFilmId} required />
      <RefSelect kind="formats" label="Format" value={formatId} onChange={setFormatId} required />
      <Label>
        Rolls you actually have
        <Input
          autoFocus={Boolean(initial.film_id)} // the film is already chosen, so start in the count
          inputMode="numeric"
          pattern="[0-9]*"
          value={counted}
          onChange={(e) => setCounted(e.target.value)}
          required
        />
      </Label>
      <div className="actions">
        <Button
          type="submit"
          size="lg"
          disabled={adjust.isPending || !/^\d+$/.test(counted)}
        >
          Save recount
        </Button>
        <Button variant="secondary" onClick={onDone}>
          Cancel
        </Button>
      </div>
      <ErrorNote error={adjust.error} />
    </form>
  );
}

function plural(n: number, word: string) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function LowStockPanel() {
  const low = useLowStock();
  if (low.isError) {
    return (
      <Alert variant="destructive">Could not check for low stock: {low.error.message}</Alert>
    );
  }
  if (!low.data || low.data.length === 0) return null;
  return (
    <section aria-labelledby="running-low-heading" className="panel low-stock">
      <h2 id="running-low-heading">Running low</h2>
      <ul className="cards">
        {low.data.map((item: LowStockItem) => (
          <li key={`${item.film.id}:${item.format.id}`} className="boxed">
            <FilmBox film={item.film} format={item.format.name} />
            <div className="record">
              <div className="record-head">
                <strong>{item.film.name}</strong>
                <span className="small">{item.format.name}</span>
              </div>
              <p className="small">
                {item.rolls_remaining < 0
                  ? `None left (${-item.rolls_remaining} short).`
                  : `${plural(item.rolls_remaining, "roll")} left.`}{" "}
                {plural(item.rolls_developed, "roll")} developed in the last {item.window_days} days,
                about {plural(item.days_of_stock, "day")} of stock at that pace.
                {item.on_bulk_spool && " There is bulk film on a spool, so you may only need to load cassettes."}
              </p>
              <div className="actions">
                <Link
                  className={buttonVariants({ variant: "secondary" })}
                  to={`/purchases?film=${item.film.id}&format=${item.format.id}`}
                >
                  Record a purchase
                </Link>
              </div>
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** One film on the shelf: its box, with the edges of the ones behind when there are more. */
function ShelfItem({
  row,
  low,
  showFormat,
  onRecount,
}: {
  row: StockRow;
  low: boolean;
  /** When the shelf mixes formats, so nothing above it says which this is. */
  showFormat: boolean;
  onRecount: () => void;
}) {
  const pile = row.rolls > 4 ? " many" : row.rolls > 1 ? " two" : "";
  return (
    <li className={`${isLong(row.format.name) ? "long" : ""}${row.rolls <= 0 ? " empty" : ""}`}>
      <button
        type="button"
        className="shelf-item"
        aria-label={`Recount ${row.film.name} ${row.format.name}, ${plural(row.rolls, "roll")}${low ? ", low" : ""}`}
        onClick={onRecount}
      >
        <span className={`pile${pile}`} style={{ "--film": filmAccent(row.film.name) } as CSSProperties}>
          <FilmBox film={row.film} format={row.format.name} />
        </span>
        <span className="caption">
          <span className="count">{row.rolls}</span>
          <span>
            <strong>{row.film.name}</strong> {showFormat && `${row.format.name} `}
            {low && <Badge>Low</Badge>}
          </span>
        </span>
      </button>
    </li>
  );
}

/** Rows of one film type or one sort order, split by format so short and long boxes line up. */
function byFormat(rows: StockRow[], sort: string): [string, StockRow[]][] {
  if (sort !== "type") return [["", rows]];
  const groups = new Map<string, StockRow[]>();
  for (const row of rows) groups.set(row.format.name, [...(groups.get(row.format.name) ?? []), row]);
  return [...groups].sort(([a], [b]) => Number(isLong(a)) - Number(isLong(b)) || a.localeCompare(b));
}

function rollSections(rows: StockRow[], sort: string) {
  if (sort === "type") {
    return TYPE_ORDER.map((type) => ({
      title: TYPE_LABEL[type],
      rows: rows.filter((row) => row.film.type === type),
    })).filter((section) => section.rows.length > 0);
  }

  rows.sort((a, b) => {
    if (sort === "fewest" && a.rolls !== b.rolls) return a.rolls - b.rolls;
    if (sort === "most" && a.rolls !== b.rolls) return b.rolls - a.rolls;
    return a.film.name.localeCompare(b.film.name) || a.format.name.localeCompare(b.format.name);
  });
  return rows.length ? [{ title: "Individual rolls", rows }] : [];
}

export function Stock() {
  const [params, setParams] = useSearchParams();
  const [showEmpty, setShowEmpty] = useState(false);
  const stock = useStock(showEmpty);
  const spools = useBulkRolls({ includeFinished: false });

  const [search, setSearch] = useState("");
  const [filmType, setFilmType] = useState("");
  const [format, setFormat] = useState<FormatRef | null>(null);
  const [rollSort, setRollSort] = useState("type");
  const [bulkSort, setBulkSort] = useState("default");
  const [filtering, setFiltering] = useState(false);
  const filterCount = [search.trim(), filmType, format, showEmpty].filter(Boolean).length;
  const query = search.trim().toLowerCase();

  function matchesFilm(film: FilmRef) {
    return (!filmType || film.type === filmType) && film.name.toLowerCase().includes(query);
  }

  const formats = new Map(stock.data?.map(({ format }) => [format.id, format.name]));
  if (format) formats.set(format.id, format.name);
  const rolls = (stock.data ?? []).filter((row) =>
    matchesFilm(row.film) && (!format || row.format.id === format.id)
  );
  const visibleSpools = (spools.data ?? []).filter((spool) => matchesFilm(spool.film));
  if (bulkSort === "remaining") visibleSpools.sort((a, b) => a.left_mm - b.left_mm);

  const low = useLowStock();
  const isLow = (row: StockRow) =>
    !!low.data?.some((l) => l.film.id === row.film.id && l.format.id === row.format.id);
  const total = stock.data?.reduce((n, row) => n + row.rolls, 0);

  // ?recount=film:format opens the recount form (the link on a refused write)
  const fromLink = params.get("recount")?.split(":");
  const [counting, setCounting] = useState(false);
  const [target, setTarget] = useState<Target | null>(
    fromLink && fromLink.length === 2 ? { film_id: fromLink[0], format_id: fromLink[1] } : null,
  );
  function closeRecount() {
    setTarget(null);
    if (params.has("recount")) {
      params.delete("recount");
      setParams(params, { replace: true });
    }
  }

  const targetRow = stock.data?.find(
    (row) => row.film.id === target?.film_id && row.format.id === target.format_id,
  );

  return (
    <div className="wide">
      <header className="page-head">
        <div>
          <h1>Stock</h1>
          {total !== undefined && <p className="muted">{plural(total, "roll")}</p>}
        </div>
        <div className="actions">
          <FilterButton
            open={filtering}
            count={filterCount}
            controls="stock-filters"
            onToggle={() => setFiltering(!filtering)}
          />
          {!counting && (
            <>
              <Button variant="secondary" onClick={() => setCounting(true)}>
                Stocktake…
              </Button>
              <Button
                variant="secondary"
                onClick={() => setTarget({ film_id: "", format_id: "" })}
              >
                Recount…
              </Button>
            </>
          )}
        </div>
      </header>

      <div id="stock-filters" className="stack panel filter-panel" hidden={!filtering}>
        <div className="row">
          <Label>
            Film name
            <Input type="search" value={search} onChange={(e) => setSearch(e.target.value)} />
          </Label>
          <Label>
            Film type
            <NativeSelect value={filmType} onChange={(e) => setFilmType(e.target.value)}>
              <NativeSelectOption value="">All types</NativeSelectOption>
              {TYPE_ORDER.map((type) => <NativeSelectOption key={type} value={type}>{TYPE_LABEL[type]}</NativeSelectOption>)}
            </NativeSelect>
          </Label>
          <Label>
            Roll format
            <NativeSelect value={format?.id ?? ""} onChange={(e) => {
              const id = e.target.value;
              setFormat(id ? { id, name: e.target.selectedOptions[0].text } : null);
            }}>
              <NativeSelectOption value="">All formats</NativeSelectOption>
              {Array.from(formats).sort((a, b) => a[1].localeCompare(b[1])).map(([id, name]) =>
                <NativeSelectOption key={id} value={id}>{name}</NativeSelectOption>
              )}
            </NativeSelect>
          </Label>
          <Label>
            Sort rolls
            <NativeSelect value={rollSort} onChange={(e) => setRollSort(e.target.value)}>
              <NativeSelectOption value="type">Group by film type</NativeSelectOption>
              <NativeSelectOption value="name">Name A–Z</NativeSelectOption>
              <NativeSelectOption value="fewest">Fewest rolls first</NativeSelectOption>
              <NativeSelectOption value="most">Most rolls first</NativeSelectOption>
            </NativeSelect>
          </Label>
        </div>
        <CheckField checked={showEmpty} onChange={setShowEmpty}>
          Show empty
        </CheckField>
      </div>

      <LowStockPanel />
      {counting && <Stocktake onDone={() => setCounting(false)} />}
      {target && (
        <Sheet label="Recount" onClose={closeRecount}>
          <RecountForm
            key={`${target.film_id}:${target.format_id}`}
            initial={target}
            row={targetRow}
            onDone={closeRecount}
          />
        </Sheet>
      )}

      {stock.isPending && <Loading boxed />}
      {stock.isError && (
        <Alert variant="destructive">{stock.error.message}</Alert>
      )}
      {stock.data && stock.data.length === 0 && <p>No individual rolls in stock.</p>}
      {!!stock.data?.length && rolls.length === 0 && <p>No individual rolls match your filters.</p>}
      {rollSections(rolls, rollSort).map(({ title, rows }) => (
        <section key={title} aria-label={title}>
          <div className="section-head">
            <h2>{title}</h2>
            <span className="muted">{plural(rows.reduce((n, row) => n + row.rolls, 0), "roll")}</span>
          </div>
          {byFormat(rows, rollSort).map(([formatName, group]) => (
            <div key={formatName} className="shelf-group">
              {formatName && <h3>{formatName}</h3>}
              <ul className="shelf">
                {group.map((row) => (
                  <ShelfItem
                    key={`${row.film.id}:${row.format.id}`}
                    row={row}
                    low={isLow(row)}
                    showFormat={!formatName}
                    onRecount={() => setTarget({ film_id: row.film.id, format_id: row.format.id })}
                  />
                ))}
              </ul>
            </div>
          ))}
        </section>
      ))}

      {spools.data && spools.data.length > 0 && (
        <section aria-labelledby="bulk-film-heading">
          <div className="section-head">
            <h2 id="bulk-film-heading">Bulk film (35mm)</h2>
            {spools.data.length > 1 && (
              <Label>
                Sort bulk film
                <NativeSelect value={bulkSort} onChange={(e) => setBulkSort(e.target.value)}>
                  <NativeSelectOption value="default">Default order</NativeSelectOption>
                  <NativeSelectOption value="remaining">Least film remaining</NativeSelectOption>
                </NativeSelect>
              </Label>
            )}
          </div>
          {visibleSpools.length === 0 && <p>No bulk film matches your filters.</p>}
          <ul className="cards">
            {visibleSpools.map((b) => (
              <li key={b.id} className="boxed">
                <FilmBox film={b.film} format="35mm" />
                <div className="record">
                  <div className="record-head">
                    <strong>{b.label}</strong>
                    <span className="small">{b.film.name}</span>
                  </div>
                  <BulkMeter
                    left_mm={b.left_mm}
                    length_mm={b.length_mm}
                    exposures_left={b.exposures_left}
                    accent={filmAccent(b.film.name)}
                  />
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
