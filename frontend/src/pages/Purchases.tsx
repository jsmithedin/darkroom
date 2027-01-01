import { type FormEvent, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDay, formatMetres, formatPounds, parsePounds } from "../lib/format";
import {
  type Movement,
  type NewMovement,
  useBulkRolls,
  useCreateMovement,
  useDeleteMovement,
  useMovements,
  useSettings,
  useUpdateMovement,
} from "../api/stock";
import { BulkMeter } from "../components/BulkMeter";
import { ConfirmButton } from "../components/Confirm";
import { ErrorNote } from "../components/ErrorNote";
import { Loading } from "../components/Loading";
import { RefSelect } from "../components/RefSelect";
import { SpoolForm } from "../components/SpoolForm";
import { todayLocal } from "../components/RollForm";
import { FilmBox } from "../filmboxes/FilmBox";

type Mode = "bought" | "spool" | "bulk" | "given";

const MODES: { mode: Mode; label: string }[] = [
  { mode: "bought", label: "Bought" },
  { mode: "spool", label: "Bulk spool" },
  { mode: "bulk", label: "Loaded from bulk" },
  { mode: "given", label: "Given away" },
];

const KIND_LABEL: Record<Movement["kind"], string> = {
  purchase: "Bought",
  bulk_load: "Loaded from bulk",
  given_away: "Given away",
  adjustment: "Recount",
  opening: "Opening stock",
};

const orNull = (s: string) => (s.trim() === "" ? null : s.trim());
const isCount = (s: string) => /^\d{1,5}$/.test(s) && Number(s) > 0;

function useSubmit() {
  const create = useCreateMovement();
  const [done, setDone] = useState(false);
  return {
    create,
    done,
    send(body: NewMovement, reset: () => void) {
      setDone(false);
      create.mutate(body, {
        onSuccess: () => {
          reset();
          setDone(true);
        },
      });
    },
    clear: () => setDone(false),
  };
}

function Result({ s }: { s: ReturnType<typeof useSubmit> }) {
  return (
    <>
      {s.done && <p role="status">Recorded.</p>}
      <ErrorNote error={s.create.error} />
    </>
  );
}

function BoughtForm({ film, format }: { film: string; format: string }) {
  const s = useSubmit();
  const [date, setDate] = useState(todayLocal());
  const [filmId, setFilmId] = useState(film);
  const [formatId, setFormatId] = useState(format);
  const [rolls, setRolls] = useState("");
  const [cost, setCost] = useState("");
  const [supplier, setSupplier] = useState("");
  const [notes, setNotes] = useState("");
  const pence = parsePounds(cost);

  function submit(e: FormEvent) {
    e.preventDefault();
    if (pence === null) return;
    s.send(
      {
        kind: "purchase",
        film_id: filmId,
        format_id: formatId,
        occurred_on: date,
        rolls: Number(rolls),
        cost_pence: pence,
        supplier: orNull(supplier),
        notes: orNull(notes),
      },
      () => {
        setRolls("");
        setCost("");
        setNotes("");
      },
    );
  }

  return (
    <form onSubmit={submit} className="stack form-grid" aria-label="Bought film">
      <Label>
        Date
        <Input type="date" value={date} onChange={(e) => setDate(e.target.value)} required />
      </Label>
      <RefSelect kind="films" label="Film" value={filmId} onChange={setFilmId} required />
      <RefSelect kind="formats" label="Format" value={formatId} onChange={setFormatId} required />
      <Label>
        Number of rolls
        <Input inputMode="numeric" value={rolls} onChange={(e) => setRolls(e.target.value)} required />
      </Label>
      <Label>
        Total cost (£)
        <Input
          inputMode="decimal"
          value={cost}
          onChange={(e) => setCost(e.target.value)}
          placeholder="the receipt total, e.g. 25.50"
          required
        />
      </Label>
      <Label>
        Supplier
        <Input value={supplier} onChange={(e) => setSupplier(e.target.value)} />
      </Label>
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <Button
        type="submit"
        size="lg"
        disabled={s.create.isPending || !isCount(rolls) || pence === null || !filmId || !formatId}
      >
        Record purchase
      </Button>
      <Result s={s} />
    </form>
  );
}

function SpoolPurchase() {
  const [added, setAdded] = useState(0);
  return (
    <>
      <SpoolForm key={added} simple onSaved={() => setAdded((n) => n + 1)} />
      {added > 0 && (
        <p role="status">
          Spool recorded. Load cassettes from it under “Loaded from bulk”.
        </p>
      )}
    </>
  );
}

function BulkForm() {
  const s = useSubmit();
  const spools = useBulkRolls({ includeFinished: false });
  const settings = useSettings();
  const [date, setDate] = useState(todayLocal());
  const [spoolId, setSpoolId] = useState("");
  const [rolls, setRolls] = useState("");
  const [exposures, setExposures] = useState("36");
  const [notes, setNotes] = useState("");
  const spool = spools.data?.find((b) => b.id === spoolId);
  const uses =
    settings.data && isCount(rolls) && isCount(exposures)
      ? Number(rolls) *
        (settings.data.leader_mm + Number(exposures) * settings.data.frame_pitch_mm)
      : null;

  function submit(e: FormEvent) {
    e.preventDefault();
    s.send(
      {
        kind: "bulk_load",
        bulk_roll_id: spoolId,
        occurred_on: date,
        rolls: Number(rolls),
        exposures_per_cassette: Number(exposures),
        notes: orNull(notes),
      },
      () => {
        setRolls("");
        setNotes("");
      },
    );
  }

  return (
    <form onSubmit={submit} className="stack form-grid" aria-label="Loaded from bulk">
      <Label>
        Date
        <Input type="date" value={date} onChange={(e) => setDate(e.target.value)} required />
      </Label>
      <Label>
        Bulk spool
        <NativeSelect value={spoolId} onChange={(e) => setSpoolId(e.target.value)} required>
          <NativeSelectOption value="">Choose…</NativeSelectOption>
          {spools.data?.map((b) => (
            <NativeSelectOption key={b.id} value={b.id}>
              {b.label} ({b.film.name})
            </NativeSelectOption>
          ))}
        </NativeSelect>
      </Label>
      {spool && (
        <BulkMeter
          left_mm={spool.left_mm}
          length_mm={spool.length_mm}
          exposures_left={spool.exposures_left}
        />
      )}
      <Label>
        Cassettes loaded
        <Input inputMode="numeric" value={rolls} onChange={(e) => setRolls(e.target.value)} required />
      </Label>
      <Label>
        Exposures per cassette
        <Input
          inputMode="numeric"
          value={exposures}
          onChange={(e) => setExposures(e.target.value)}
          required
        />
      </Label>
      {uses !== null && (
        <p className="small">
          Uses about {formatMetres(uses)}
          {spool && uses > spool.left_mm ? ", more than is left on the spool." : "."}
        </p>
      )}
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <Button
        type="submit"
        size="lg"
        disabled={s.create.isPending || !spoolId || !isCount(rolls) || !isCount(exposures)}
      >
        Record load
      </Button>
      <Result s={s} />
    </form>
  );
}

function GivenForm({ film, format }: { film: string; format: string }) {
  const s = useSubmit();
  const [date, setDate] = useState(todayLocal());
  const [filmId, setFilmId] = useState(film);
  const [formatId, setFormatId] = useState(format);
  const [rolls, setRolls] = useState("");
  const [notes, setNotes] = useState("");

  function submit(e: FormEvent) {
    e.preventDefault();
    s.send(
      {
        kind: "given_away",
        film_id: filmId,
        format_id: formatId,
        occurred_on: date,
        rolls: -Number(rolls), // stock goes down
        notes: orNull(notes),
      },
      () => {
        setRolls("");
        setNotes("");
      },
    );
  }

  return (
    <form onSubmit={submit} className="stack form-grid" aria-label="Given away">
      <Label>
        Date
        <Input type="date" value={date} onChange={(e) => setDate(e.target.value)} required />
      </Label>
      <RefSelect kind="films" label="Film" value={filmId} onChange={setFilmId} required />
      <RefSelect kind="formats" label="Format" value={formatId} onChange={setFormatId} required />
      <Label>
        Number of rolls given away
        <Input inputMode="numeric" value={rolls} onChange={(e) => setRolls(e.target.value)} required />
      </Label>
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <Button
        type="submit"
        size="lg"
        disabled={s.create.isPending || !isCount(rolls) || !filmId || !formatId}
      >
        Record given away
      </Button>
      <Result s={s} />
    </form>
  );
}

function MovementEdit({ m, onDone }: { m: Movement; onDone: () => void }) {
  const update = useUpdateMovement();
  const [date, setDate] = useState(m.occurred_on);
  const [rolls, setRolls] = useState(String(Math.abs(m.rolls)));
  const [cost, setCost] = useState(m.cost_pence === null ? "" : (m.cost_pence / 100).toFixed(2));
  const [supplier, setSupplier] = useState(m.supplier ?? "");
  const [exposures, setExposures] = useState(String(m.exposures_per_cassette ?? ""));
  const [notes, setNotes] = useState(m.notes ?? "");
  const hasRolls = m.kind !== "adjustment";

  function submit(e: FormEvent) {
    e.preventDefault();
    const body: Record<string, unknown> = { id: m.id, occurred_on: date, notes: orNull(notes) };
    if (hasRolls) body.rolls = (m.kind === "given_away" ? -1 : 1) * Number(rolls);
    if (m.kind === "purchase") {
      const pence = parsePounds(cost);
      if (pence !== null) body.cost_pence = pence;
      body.supplier = orNull(supplier);
    }
    if (m.kind === "bulk_load") body.exposures_per_cassette = Number(exposures);
    update.mutate(body as { id: string } & Record<string, unknown>, { onSuccess: onDone });
  }

  return (
    <form onSubmit={submit} className="stack" aria-label="Edit movement">
      <Label>
        Date
        <Input type="date" value={date} onChange={(e) => setDate(e.target.value)} required />
      </Label>
      {hasRolls && (
        <Label>
          Rolls
          <Input inputMode="numeric" value={rolls} onChange={(e) => setRolls(e.target.value)} />
        </Label>
      )}
      {m.kind === "purchase" && (
        <>
          <Label>
            Total cost (£)
            <Input inputMode="decimal" value={cost} onChange={(e) => setCost(e.target.value)} />
          </Label>
          <Label>
            Supplier
            <Input value={supplier} onChange={(e) => setSupplier(e.target.value)} />
          </Label>
        </>
      )}
      {m.kind === "bulk_load" && (
        <Label>
          Exposures per cassette
          <Input
            inputMode="numeric"
            value={exposures}
            onChange={(e) => setExposures(e.target.value)}
          />
        </Label>
      )}
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <div className="row">
        <Button type="submit" size="lg" disabled={update.isPending}>
          Save changes
        </Button>
        <Button variant="secondary" onClick={onDone}>
          Cancel
        </Button>
      </div>
      <ErrorNote error={update.error} />
    </form>
  );
}

function MovementCard({ m }: { m: Movement }) {
  const [editing, setEditing] = useState(false);
  const remove = useDeleteMovement();
  if (editing) {
    return (
      <li>
        <MovementEdit m={m} onDone={() => setEditing(false)} />
      </li>
    );
  }
  const details = [
    m.cost_pence !== null ? formatPounds(m.cost_pence) : "",
    m.supplier ?? "",
    m.metres_mm !== null ? `${formatMetres(m.metres_mm)} of film` : "",
    m.notes ?? "",
  ].filter(Boolean);
  return (
    <li className="boxed">
      <FilmBox film={m.film} format={m.format.name} />
      <div className="record">
        <div className="record-head">
          <strong>
            {m.rolls > 0 ? "+" : ""}
            {m.rolls} {m.film.name}
          </strong>
          <span className="small">{m.format.name}</span>
        </div>
        <p className="small">
          {KIND_LABEL[m.kind]}
          {m.kind === "adjustment" && m.counted_to !== null && ` (counted ${m.counted_to})`},{" "}
          <time dateTime={m.occurred_on}>{formatDay(m.occurred_on)}</time>
        </p>
        {details.length > 0 && <p className="small">{details.join(", ")}</p>}
        <div className="actions">
          <Button variant="secondary" onClick={() => setEditing(true)}>
            Edit
          </Button>
          <ConfirmButton
            variant="destructive"
            disabled={remove.isPending}
            title="Delete this entry?"
            detail="The stock figure will change."
            onConfirm={() => remove.mutate(m.id)}
          >
            Delete
          </ConfirmButton>
        </div>
        <ErrorNote error={remove.error} />
      </div>
    </li>
  );
}

function RecentMovements() {
  const [kind, setKind] = useState("");
  const [film, setFilm] = useState("");
  const movements = useMovements({ kind, film });
  const items = movements.data?.pages.flatMap((p) => p.items) ?? [];
  const total = movements.data?.pages.at(-1)?.total ?? 0;
  return (
    <section aria-label="Recent entries">
      <h2>Recent entries</h2>
      <div className="row list-filters">
        <Label>
          Show type
          <NativeSelect value={kind} onChange={(e) => setKind(e.target.value)}>
            <NativeSelectOption value="">All types</NativeSelectOption>
            {Object.entries(KIND_LABEL).map(([value, label]) => (
              <NativeSelectOption key={value} value={value}>
                {label}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        </Label>
        <RefSelect kind="films" label="Show film" value={film} onChange={setFilm} emptyLabel="All films" />
      </div>
      {movements.isPending && <Loading boxed />}
      {movements.isError && (
        <Alert variant="destructive">{movements.error.message}</Alert>
      )}
      {movements.data && items.length === 0 && (
        <p>{kind || film ? "No matching entries." : "Nothing recorded yet."}</p>
      )}
      <ul className="cards">
        {items.map((m) => <MovementCard key={m.id} m={m} />)}
      </ul>
      {movements.hasNextPage && (
        <Button
          variant="secondary"
          disabled={movements.isFetchingNextPage}
          onClick={() => movements.fetchNextPage()}
        >
          Show more ({total - items.length} older)
        </Button>
      )}
    </section>
  );
}

export function Purchases() {
  const [params] = useSearchParams();
  const [mode, setMode] = useState<Mode>("bought");
  const film = params.get("film") ?? "";
  const format = params.get("format") ?? "";

  return (
    <>
      <h1>Purchases</h1>
      <div className="notebook wide">
        <div>
          <Tabs value={mode} onValueChange={(next: Mode) => setMode(next)}>
            <TabsList aria-label="What happened" className="mb-5.5">
              {MODES.map((m) => (
                <TabsTrigger key={m.mode} value={m.mode}>
                  {m.label}
                </TabsTrigger>
              ))}
            </TabsList>
            <TabsContent value="bought">
              <BoughtForm film={film} format={format} />
            </TabsContent>
            <TabsContent value="spool">
              <SpoolPurchase />
            </TabsContent>
            <TabsContent value="bulk">
              <BulkForm />
            </TabsContent>
            <TabsContent value="given">
              <GivenForm film={film} format={format} />
            </TabsContent>
          </Tabs>
        </div>
        <RecentMovements />
      </div>
    </>
  );
}
